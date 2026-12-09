import { normalizedCacheExchange } from '@graphql-cache/exchange/normalized-cache-exchange';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import {
  type CacheRevision,
  parseCacheRevision,
} from '@graphql-cache/protocol';
import type { RunningTimerQuery } from '@service-storage/graphql/generated/graphql';
import {
  type Client,
  createClient,
  type Exchange,
  makeOperation,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { filter, fromPromise, mergeMap, pipe } from 'wonka';
import { createRunningTimer } from './running-timer';

const hooks = vi.hoisted(() => ({
  reconnect: undefined as (() => Promise<unknown>) | undefined,
}));

vi.mock('../queries/time-tracking-changes', () => ({
  refreshOnTimeTrackingChanges: (
    _onChange: unknown,
    onReconnect: () => Promise<unknown>
  ) => {
    hooks.reconnect = onReconnect;
  },
}));
vi.mock('@core/util/connectivity', () => ({
  createBrowserOfflineSignal: () => () => false,
  deviceLooksOffline: () => false,
}));

const STARTED_MS = Date.parse('2026-11-23T10:00:00.000Z');
const MINUTE = 60_000;
/** The server's clock runs this far ahead of the device's. */
const SKEW = 30_000;

/** A reply of the timer started at `STARTED_MS`, read on the server at `serverNowMs`. */
function timerData(
  serverNowMs: number,
  taskName = 'Wireframes'
): RunningTimerQuery {
  return {
    user: {
      id: 'user-1',
      timeTracking: {
        id: 'user-1',
        serverNow: new Date(serverNowMs).toISOString(),
        runningTimer: {
          id: 'timer-1',
          taskId: 'task-1',
          startedAt: new Date(STARTED_MS).toISOString(),
          plannedSessionId: null,
          task: {
            __typename: 'GraphqlSoupDocument',
            id: 'task-1',
            name: taskName,
          },
        },
      },
    },
  };
}

let deviceNow = 0;
let revisionCount = 0;
/** What the cache holds: the last reply the server sent, kept as it was. */
let stored: RunningTimerQuery | undefined;
let affected: ((keys: number[]) => void) | undefined;
let opKey = 0;
let sent: Operation | undefined;
/** Replies the server holds back until `answer` releases them. */
let holding = false;
let held: (() => void)[] = [];
let lifetime = new AbortController();
let dispose: (() => void) | undefined;

function nextRevision(): CacheRevision {
  revisionCount += 1;
  return parseCacheRevision(String(revisionCount));
}

function answer(): void {
  holding = false;
  for (const release of held.splice(0)) release();
}

/**
 * A client whose cache holds `stored` and whose server reads its clock as
 * each request arrives.
 */
function cachedClient(): Client {
  const network: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation: Operation) => operation.kind === 'query'),
      mergeMap((operation: Operation) =>
        fromPromise(
          (async (): Promise<OperationResult> => {
            sent = operation;
            const serverNow = deviceNow + SKEW;
            if (holding) {
              await new Promise<void>((release) => held.push(release));
            }
            stored = timerData(serverNow);
            return {
              operation,
              data: stored,
              stale: false,
              hasNext: false,
            };
          })()
        )
      )
    );
  return createClient({
    url: '/graphql',
    exchanges: [
      normalizedCacheExchange(
        {
          ...createNoopCacheHost(),
          disabled: false,
          watchQuery: async (args) => {
            opKey = args.opKey;
            if (!stored) return { kind: 'miss', revision: nextRevision() };
            return { kind: 'hit', revision: nextRevision(), data: stored };
          },
          onOpsAffected: (listener) => {
            affected = listener;
            return () => {};
          },
        },
        { signal: lifetime.signal }
      ),
      network,
    ],
  });
}

function mountTimer(client: Client) {
  return createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return createRunningTimer({
      client: () => client,
      enabled: () => true,
    });
  });
}

type TimerState = ReturnType<typeof mountTimer>;

/** Seconds since the stored start on the server's clock. */
function serverSeconds(): number {
  return Math.floor((deviceNow + SKEW - STARTED_MS) / 1000);
}

/** Seconds since the stored start on the device's own clock. */
function deviceSeconds(): number {
  return Math.floor((deviceNow - STARTED_MS) / 1000);
}

/** Waits until `state` shows the cache's copy of the timer named `name`. */
async function shows(state: TimerState, name: string): Promise<void> {
  await vi.waitFor(() => expect(state.timer()?.task?.name).toBe(name));
}

/**
 * Another tab's reply reaches this page's view of the cache; a hidden page
 * gets it only once it shows again, minutes after the reply was sent.
 */
async function deliverCacheChange(
  state: TimerState,
  serverNowMs: number
): Promise<void> {
  await vi.waitFor(() => expect(affected).toBeDefined());
  stored = timerData(serverNowMs, 'Wireframes (other tab)');
  affected?.([opKey]);
  await shows(state, 'Wireframes (other tab)');
}

/**
 * The query runs again from the cache, as when the cache engine reopens after
 * the page was away; urql first replays the shown answer marked stale.
 */
async function runAgainFromCache(
  client: Client,
  state: TimerState
): Promise<void> {
  await vi.waitFor(() => expect(sent).toBeDefined());
  const operation = sent as Operation;
  const cached = stored?.user.timeTracking.serverNow;
  if (cached) stored = timerData(Date.parse(cached), 'Wireframes (cached)');
  client.reexecuteOperation(
    makeOperation(operation.kind, operation, {
      ...operation.context,
      requestPolicy: 'cache-first',
    })
  );
  await shows(state, 'Wireframes (cached)');
}

beforeEach(() => {
  deviceNow = STARTED_MS + 2 * MINUTE;
  revisionCount = 0;
  stored = undefined;
  affected = undefined;
  sent = undefined;
  holding = false;
  held = [];
  hooks.reconnect = undefined;
  lifetime = new AbortController();
  vi.spyOn(Date, 'now').mockImplementation(() => deviceNow);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  answer();
  lifetime.abort();
  vi.restoreAllMocks();
});

it('counts from the stored start and holds Start until the server answers', async () => {
  stored = timerData(STARTED_MS);
  holding = true;
  const state = mountTimer(cachedClient());

  await vi.waitFor(() => expect(state.timer()).toBeDefined());
  expect(state.pending()).toBe(true);
  expect(state.seconds()).toBe(deviceSeconds());

  answer();
  await vi.waitFor(() => expect(state.pending()).toBe(false));
  expect(state.seconds()).toBe(serverSeconds());
});

it('keeps counting from the start when a reply from another tab reaches this page late', async () => {
  const state = mountTimer(cachedClient());
  await vi.waitFor(() => expect(state.pending()).toBe(false));
  expect(state.seconds()).toBe(serverSeconds());

  const otherTabRead = deviceNow + SKEW + MINUTE;
  deviceNow += 5 * MINUTE;
  await deliverCacheChange(state, otherTabRead);

  expect(state.seconds()).toBe(serverSeconds());
});

it('keeps counting from the start when the query runs again from the cache', async () => {
  const client = cachedClient();
  const state = mountTimer(client);
  await vi.waitFor(() => expect(state.pending()).toBe(false));

  deviceNow += 5 * MINUTE;
  await runAgainFromCache(client, state);

  expect(state.seconds()).toBe(serverSeconds());
});

it('counts from the start after a remount while the cache holds an older reply', async () => {
  const client = cachedClient();
  const first = mountTimer(client);
  await vi.waitFor(() => expect(first.pending()).toBe(false));
  dispose?.();

  deviceNow += 5 * MINUTE;
  const second = mountTimer(client);
  await vi.waitFor(() => expect(second.pending()).toBe(false));
  expect(second.seconds()).toBe(serverSeconds());

  deviceNow += 5 * MINUTE;
  await runAgainFromCache(client, second);
  expect(second.seconds()).toBe(serverSeconds());
});

it('keeps the clock it had when a reply arrives after the page was frozen', async () => {
  const state = mountTimer(cachedClient());
  await vi.waitFor(() => expect(state.pending()).toBe(false));

  holding = true;
  const refetch = hooks.reconnect?.();
  await vi.waitFor(() => expect(held).toHaveLength(1));
  deviceNow += 5 * MINUTE;
  answer();
  await refetch;

  expect(state.seconds()).toBe(serverSeconds());
});
