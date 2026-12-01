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

vi.mock('../queries/time-tracking-changes', () => ({
  refreshOnTimeTrackingChanges: () => undefined,
}));
vi.mock('@core/util/connectivity', () => ({
  createBrowserOfflineSignal: () => () => false,
  deviceLooksOffline: () => false,
}));

const STARTED_MS = Date.parse('2026-11-23T10:00:00.000Z');
const MINUTE = 60_000;

/** A reply of the running timer started at `STARTED_MS`, read at `serverNowMs`. */
function timerData(serverNowMs: number): RunningTimerQuery {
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
          task: {
            __typename: 'GraphqlSoupDocument',
            id: 'task-1',
            name: 'Wireframes',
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
let dispose: (() => void) | undefined;

function nextRevision(): CacheRevision {
  revisionCount += 1;
  return parseCacheRevision(String(revisionCount));
}

/**
 * A client whose cache holds `stored` and whose server answers once
 * `answer` resolves, with its clock read at that moment.
 */
function cachedClient(answer: () => Promise<void>): Client {
  const network: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation: Operation) => operation.kind === 'query'),
      mergeMap((operation: Operation) =>
        fromPromise(
          (async (): Promise<OperationResult> => {
            sent = operation;
            await answer();
            stored = timerData(deviceNow);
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
      normalizedCacheExchange({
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
      }),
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

/**
 * Another tab's reply reaches this page's view of the cache. A hidden page
 * gets it only once it shows again, minutes after that reply was sent.
 */
async function deliverCacheChange(): Promise<void> {
  await vi.waitFor(() => expect(affected).toBeDefined());
  const reads = revisionCount;
  affected?.([opKey]);
  await vi.waitFor(() => expect(revisionCount).toBeGreaterThan(reads));
  await new Promise((resolve) => setTimeout(resolve, 20));
}

/**
 * The query runs again from the cache, as when the cache engine reopens after
 * the page was away; urql first replays the shown answer marked stale.
 */
async function runAgainFromCache(client: Client): Promise<void> {
  await vi.waitFor(() => expect(sent).toBeDefined());
  const operation = sent as Operation;
  const reads = revisionCount;
  client.reexecuteOperation(
    makeOperation(operation.kind, operation, {
      ...operation.context,
      requestPolicy: 'cache-first',
    })
  );
  await vi.waitFor(() => expect(revisionCount).toBeGreaterThan(reads));
  await new Promise((resolve) => setTimeout(resolve, 20));
}

/** Elapsed seconds since the timer's stored start, on the device's clock. */
function trueSeconds(): number {
  return Math.floor((deviceNow - STARTED_MS) / 1000);
}

beforeEach(() => {
  deviceNow = STARTED_MS + 2 * MINUTE;
  revisionCount = 0;
  stored = undefined;
  affected = undefined;
  sent = undefined;
  vi.spyOn(Date, 'now').mockImplementation(() => deviceNow);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.restoreAllMocks();
});

it('counts from the stored start before the server answers', async () => {
  stored = timerData(STARTED_MS);
  const state = mountTimer(cachedClient(() => new Promise(() => {})));

  await vi.waitFor(() => expect(state.timer()).toBeDefined());
  expect(state.seconds()).toBe(trueSeconds());
  deviceNow += 5 * MINUTE;
  expect(state.seconds()).toBe(trueSeconds());
});

it('keeps counting from the start when a reply from another tab reaches this page late', async () => {
  const state = mountTimer(cachedClient(async () => {}));
  await vi.waitFor(() => expect(state.timer()).toBeDefined());
  expect(state.seconds()).toBe(trueSeconds());

  stored = timerData(deviceNow + MINUTE);
  deviceNow += 5 * MINUTE;
  await deliverCacheChange();

  expect(state.seconds()).toBe(trueSeconds());
});

it('keeps counting from the start when the query runs again from the cache', async () => {
  const client = cachedClient(async () => {});
  const state = mountTimer(client);
  await vi.waitFor(() => expect(state.timer()).toBeDefined());

  deviceNow += 5 * MINUTE;
  await runAgainFromCache(client);

  expect(state.seconds()).toBe(trueSeconds());
});

it('counts from the start after a remount while the cache holds an older reply', async () => {
  const client = cachedClient(async () => {});
  const first = mountTimer(client);
  await vi.waitFor(() => expect(first.timer()).toBeDefined());
  dispose?.();

  deviceNow += 5 * MINUTE;
  const second = mountTimer(client);
  await vi.waitFor(() => expect(second.timer()).toBeDefined());
  expect(second.seconds()).toBe(trueSeconds());

  deviceNow += 5 * MINUTE;
  await runAgainFromCache(client);
  expect(second.seconds()).toBe(trueSeconds());
});
