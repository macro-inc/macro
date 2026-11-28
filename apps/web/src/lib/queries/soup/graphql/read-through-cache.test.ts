import {
  createClient,
  type Exchange,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { describe, expect, it, vi } from 'vitest';
import { filter, makeSubject, merge, pipe, tap } from 'wonka';

const getGraphqlSoupClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupNetworkClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupCacheHostMock = vi.hoisted(() => vi.fn());
const readRecordsByKeysMock = vi.hoisted(() => vi.fn());
const mapGraphqlSoupItemMock = vi.hoisted(() => vi.fn((item) => item));
const mapSoupPageToEntityListMock = vi.hoisted(() =>
  vi.fn(
    (page, _options?: { showSupportedForeignEntities?: boolean }) => page.items
  )
);
const makeGraphqlSoupInputMock = vi.hoisted(() => vi.fn());

vi.mock('../../../graphql-cache/exchange/record-selection', () => ({
  selectRecords: vi.fn((document) => ({ document })),
  readRecordsByKeys: readRecordsByKeysMock,
}));

vi.mock('../../../graphql-cache/exchange/normalized-cache-exchange', () => ({
  normalizedCacheResultMetadata: (result: OperationResult) =>
    result.extensions?.__macroNormalizedCache,
}));

vi.mock('@service-storage/graphql-soup', () => ({
  emailThreadSortTs: (record: {
    latestInboundMessageTs?: string;
    updatedAt: string;
  }) => record.latestInboundMessageTs ?? record.updatedAt,
  getGraphqlSoupClient: getGraphqlSoupClientMock,
  getGraphqlSoupNetworkClient: getGraphqlSoupNetworkClientMock,
  getGraphqlSoupCacheHost: getGraphqlSoupCacheHostMock,
  hasGraphqlCacheHost: () => getGraphqlSoupCacheHostMock() !== undefined,
  graphqlSoupProjectionSupported: () => true,
  mapGraphqlSoupItem: mapGraphqlSoupItemMock,
}));

vi.mock('./ast', () => ({
  makeGraphqlSoupInput: makeGraphqlSoupInputMock,
}));

vi.mock('../transform-utils', () => ({
  mapApiSoupItemToEntity: vi.fn((item) => item),
  mapSoupPageToEntityList: mapSoupPageToEntityListMock,
}));

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

import { ChannelListSoupDocument } from '../../../service-clients/service-storage/graphql/generated/graphql';
import {
  cached,
  deferred,
  graphqlSoupPage,
  makeFakeClient,
  REVISION_1,
} from './by-id-read.test-helpers';
import { readPagesThroughCache } from './read-through-cache';

describe('a catch-up read through the cache', () => {
  const read = (controller = new AbortController()) =>
    readPagesThroughCache({
      document: ChannelListSoupDocument,
      input: { initial: { limit: 1 } },
      pages: 2,
      signal: controller.signal,
      trace: { run: (work) => work() },
    });

  it('fails with the error the client throws as it is acquired', async () => {
    const failure = new Error('no session to build the client for');
    getGraphqlSoupClientMock.mockImplementation(() => {
      throw failure;
    });
    try {
      const result = await read();
      expect(result.isErr() && result.error).toEqual({
        kind: 'request',
        error: failure,
      });
    } finally {
      getGraphqlSoupClientMock.mockReset();
    }
  });

  it('fails with the error a client throws as it starts the request', async () => {
    const failure = new Error('the client could not start the request');
    getGraphqlSoupClientMock.mockReturnValue({
      executeQuery() {
        throw failure;
      },
    });
    const result = await read();
    expect(result.isErr() && result.error).toEqual({
      kind: 'request',
      error: failure,
    });
  });

  it('fails with the error an exchange throws as the answer is subscribed to', async () => {
    const failure = new Error('an exchange failed on subscribing');
    getGraphqlSoupClientMock.mockReturnValue({
      executeQuery() {
        // A wonka source that throws as it starts.
        return () => {
          throw failure;
        };
      },
    });
    const result = await read();
    expect(result.isErr() && result.error).toEqual({
      kind: 'request',
      error: failure,
    });
  });

  it('sends nothing once aborted before it starts', async () => {
    const client = makeFakeClient();
    getGraphqlSoupClientMock.mockReturnValue(client.client);
    const controller = new AbortController();
    controller.abort(new Error('account changed'));
    const result = await read(controller);
    expect(result.isErr() && result.error).toEqual({ kind: 'aborted' });
    expect(client.executions).toHaveLength(0);
  });

  it('sends no next page once aborted after a write acknowledgement', async () => {
    const dispatched: Operation[] = [];
    const answers = makeSubject<OperationResult>();
    // Records each operation and answers only what the test sends.
    const exchange: Exchange = () => (operations) =>
      merge([
        pipe(
          operations,
          tap((operation) => dispatched.push(operation)),
          filter((_operation): _operation is never => false)
        ),
        answers.source,
      ]);
    getGraphqlSoupClientMock.mockReturnValue(
      createClient({
        url: 'https://example.test/graphql',
        exchanges: [exchange],
      })
    );
    const written = deferred<string>();
    const controller = new AbortController();
    const reading = readPagesThroughCache({
      document: ChannelListSoupDocument,
      input: { initial: { limit: 1 } },
      pages: 2,
      signal: controller.signal,
      trace: { run: (work) => work() },
    });
    answers.next({
      operation: dispatched[0],
      data: graphqlSoupPage({ items: [cached], next_cursor: 'next' }),
      stale: false,
      hasNext: false,
      extensions: {
        __macroNormalizedCache: {
          source: 'live-network',
          persistence: written.promise,
        },
      },
    });
    await Promise.resolve();
    written.resolve(REVISION_1);
    queueMicrotask(() => controller.abort(new Error('account changed')));
    const result = await reading;
    expect(result.isErr() && result.error).toEqual({ kind: 'aborted' });
    expect(dispatched.filter(({ kind }) => kind === 'query')).toHaveLength(1);
  });
});
