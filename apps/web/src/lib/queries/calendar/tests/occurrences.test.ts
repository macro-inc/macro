import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import {
  type Client,
  CombinedError,
  createClient,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { empty, makeSubject, mergeMap, pipe, type Subject } from 'wonka';
import { mapCalendarOccurrence } from '../graphql/map';
import type { CalendarOccurrencePage } from '../graphql/range';
import {
  graphqlOccurrence,
  graphqlOccurrencePage,
} from '../graphql/tests/fixtures';
import {
  createCalendarOccurrenceQueryRange,
  fetchCalendarOccurrences,
} from '../occurrences';

const network = vi.hoisted(() => ({ client: undefined as Client | undefined }));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupNetworkClient: () => network.client,
  getGraphqlSoupClient: () => network.client,
}));

const range = {
  start: '2026-08-01T04:00:00.000Z',
  end: '2026-09-01T04:00:00.000Z',
  startDate: '2026-08-01',
  endDate: '2026-09-01',
};

/** A server that answers each request when told to, and logs teardowns. */
function fakeServer() {
  const requests: Array<{
    operation: Operation;
    response: Subject<OperationResult>;
  }> = [];
  const torndown: number[] = [];
  network.client = createClient({
    url: 'http://test/graphql',
    exchanges: [
      () => (operations$) =>
        pipe(
          operations$,
          mergeMap((operation) => {
            if (operation.kind === 'teardown') {
              torndown.push(operation.key);
              return empty;
            }
            const response = makeSubject<OperationResult>();
            requests.push({ operation, response });
            return response.source;
          })
        ),
    ],
  });
  const next = () => new Promise((resolve) => setTimeout(resolve, 0));
  async function answer(
    index: number,
    result: Pick<OperationResult, 'data' | 'error'>
  ) {
    await vi.waitFor(() => expect(requests.length).toBeGreaterThan(index));
    const { operation, response } = requests[index];
    response.next({ operation, stale: false, hasNext: false, ...result });
    await next();
  }
  const page = (calendarOccurrences: CalendarOccurrencePage) => ({
    data: { user: { id: 'user-1', calendarOccurrences } },
  });
  return { requests, torndown, answer, page };
}

describe('fetchCalendarOccurrences', () => {
  beforeEach(() => {
    network.client = undefined;
  });

  it('reads every page from the server and deduplicates occurrences', async () => {
    const server = fakeServer();
    const first = graphqlOccurrence();
    const second = graphqlOccurrence({
      id: 'event-1:2026-10-13T09:00:00+00:00',
      occurrenceKey: '2026-10-13T09:00:00+00:00',
    });
    const read = fetchCalendarOccurrences(range, new AbortController().signal);

    await server.answer(
      0,
      server.page(
        graphqlOccurrencePage([first], {
          hasNextPage: true,
          endCursor: 'next-page',
        })
      )
    );
    await server.answer(
      1,
      server.page(
        graphqlOccurrencePage([first, second], { syncStatus: 'SYNCING' })
      )
    );

    await expect(read).resolves.toEqual({
      items: [first, second].map(mapCalendarOccurrence),
      syncStatus: CalendarSyncStatus.syncing,
    });
    expect(
      server.requests.map(({ operation }) => ({
        input: operation.variables?.input,
        policy: operation.context.requestPolicy,
      }))
    ).toEqual([
      { input: { ...range, first: 2000 }, policy: 'network-only' },
      {
        input: { ...range, first: 2000, after: 'next-page' },
        policy: 'network-only',
      },
    ]);
  });

  it('tears its request down when its signal aborts', async () => {
    const server = fakeServer();
    const controller = new AbortController();
    const read = fetchCalendarOccurrences(range, controller.signal);
    await vi.waitFor(() => expect(server.requests).toHaveLength(1));

    const rejected = expect(read).rejects.toThrow('cache answered');
    controller.abort(new Error('cache answered'));

    await rejected;
    expect(server.torndown).toEqual([server.requests[0].operation.key]);
  });

  it('rejects with the server error', async () => {
    const server = fakeServer();
    const error = new CombinedError({ networkError: new Error('offline') });
    const rejected = expect(fetchCalendarOccurrences(range)).rejects.toBe(
      error
    );
    await server.answer(0, { data: undefined, error });

    await rejected;
  });

  it('rejects a missing cursor when another page is expected', async () => {
    const server = fakeServer();
    const rejected = expect(fetchCalendarOccurrences(range)).rejects.toThrow(
      'Calendar occurrence pagination returned an invalid cursor'
    );
    await server.answer(
      0,
      server.page(graphqlOccurrencePage([], { hasNextPage: true }))
    );

    await rejected;
  });

  it('rejects a repeated cursor', async () => {
    const server = fakeServer();
    const rejected = expect(fetchCalendarOccurrences(range)).rejects.toThrow(
      'Calendar occurrence pagination returned an invalid cursor'
    );
    const repeated = graphqlOccurrencePage([], {
      hasNextPage: true,
      endCursor: 'repeated',
    });
    await server.answer(0, server.page(repeated));
    await server.answer(1, server.page(repeated));

    await rejected;
  });
});

describe('calendar range helpers', () => {
  it('uses UTC instants with local all-day boundaries', () => {
    const start = new Date(2026, 7, 3, 0, 0, 0);
    const end = new Date(2026, 7, 10, 0, 0, 0);

    expect(createCalendarOccurrenceQueryRange(start, end)).toEqual({
      start: start.toISOString(),
      end: end.toISOString(),
      startDate: '2026-08-03',
      endDate: '2026-08-10',
    });
  });
});
