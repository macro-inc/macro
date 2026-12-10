import { lastSendOrder } from '@app/lib/urql-solid/send-order';
import { normalizedCacheExchange } from '@graphql-cache/exchange/normalized-cache-exchange';
import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import { parseCacheRevision, type ReadResult } from '@graphql-cache/protocol';
import {
  CombinedError,
  createClient,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { errAsync, ok, okAsync, type Result, ResultAsync } from 'neverthrow';
import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';
import { filter, fromPromise, mergeMap, pipe, share, takeUntil } from 'wonka';
import {
  createPipelineEntriesQuery,
  type PipelineEntriesQuery,
} from '../queries/pipeline-entries';
import { createPipelineEntryCells } from './pipeline-entry-cells';

vi.mock('@app/lib/analytics', () => ({ analytics: { track: vi.fn() } }));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: vi.fn(),
}));

const record = { type: 'company', id: 'acme' } as const;
const key = 'row:note';

function answer(note: string) {
  return {
    user: {
      soup: {
        items: [
          {
            __typename: 'GraphqlSoupCrmCompany',
            pipelineEntries: [
              {
                __typename: 'GraphqlCrmPipelineEntry',
                id: 'row',
                pipeline: {
                  __typename: 'GraphqlCrmPipeline',
                  id: 'pipeline',
                  name: 'Sales',
                  sharing: 'PRIVATE',
                  tableId: 'table',
                  canEdit: true,
                },
                cells: [
                  {
                    __typename: 'GraphqlCrmPipelineCell',
                    column: {
                      __typename: 'GraphqlCrmPipelineColumn',
                      currencyColumnId: null,
                      systemDefault: null,
                      id: 'note',
                      name: 'Note',
                      dataType: 'STRING',
                      isMultiSelect: false,
                      specificEntityType: null,
                      writable: true,
                      options: [],
                    },
                    value: {
                      __typename: 'GraphqlStringPropertyValue',
                      stringValue: note,
                    },
                  },
                ],
              },
            ],
          },
        ],
      },
    },
  };
}

/**
 * A server that reads its note when a request arrives and answers when told,
 * behind the on-device cache unless `cached` is false.
 */
function heldServer({ cached = true } = {}) {
  let note = 'old';
  const closed = new AbortController();
  const requests: Array<{
    operation: Operation;
    read: string;
    answer: (result: OperationResult) => void;
  }> = [];
  const stored = new Map<string, unknown>();
  const storeKey = (args: { query: string; variables?: unknown }) =>
    JSON.stringify([args.query, args.variables]);
  const cache = normalizedCacheExchange(
    {
      ...createNoopCacheHost(),
      disabled: false,
      async readQuery(args): Promise<ReadResult> {
        const data = stored.get(storeKey(args));
        return data === undefined ? { kind: 'miss' } : { kind: 'hit', data };
      },
      async writeQuery(args) {
        stored.set(storeKey(args), args.data);
        return {
          revision: parseCacheRevision('1'),
          revisionAdvanced: true,
          changed: [],
          affectedOps: [],
          reset: false,
        };
      },
      onOpsAffected: () => () => {},
    },
    { signal: closed.signal }
  );
  const client = createClient({
    url: '/graphql',
    exchanges: [
      ...(cached ? [cache] : []),
      () => (operations) => {
        const shared = pipe(operations, share);
        return pipe(
          shared,
          filter((operation: Operation) => operation.kind === 'query'),
          mergeMap((operation: Operation) =>
            pipe(
              fromPromise(
                new Promise<OperationResult>((resolve) =>
                  requests.push({ operation, read: note, answer: resolve })
                )
              ),
              takeUntil(
                pipe(
                  shared,
                  filter(
                    (next: Operation) =>
                      next.kind === 'teardown' && next.key === operation.key
                  )
                )
              )
            )
          )
        );
      },
    ],
  });
  return {
    client,
    requests,
    close: () => closed.abort(),
    commit: (next: string) => {
      note = next;
    },
    answer(index: number) {
      const request = requests[index];
      request.answer({
        operation: request.operation,
        data: answer(request.read),
        stale: false,
        hasNext: false,
      });
    },
    fail(index: number) {
      const request = requests[index];
      request.answer({
        operation: request.operation,
        error: new CombinedError({ networkError: new Error('offline') }),
        stale: false,
        hasNext: false,
      });
    },
  };
}

const stored = (entries: PipelineEntriesQuery) =>
  entries.entries()[0]?.cells[0]?.value;

function mountCard(
  server: ReturnType<typeof heldServer>,
  { withLoadingReader = false } = {}
) {
  let tick!: () => void;
  const state = createRoot((dispose) => {
    const entries = createPipelineEntriesQuery(
      () => server.client,
      () => record
    );
    const cells = createPipelineEntryCells(entries, (next) => {
      tick = next;
      return () => {};
    });
    // The record page's Discussion reads the same entries, cache first.
    if (withLoadingReader)
      createPipelineEntriesQuery(
        () => server.client,
        () => record,
        'cache-first'
      );
    return { entries, cells, dispose };
  });
  return {
    ...state,
    tick: () => tick(),
    dispose: () => {
      state.dispose();
      server.close();
    },
  };
}

it('reads the card again on each poll, skipping a turn while a read or a save is out', async () => {
  const server = heldServer();
  const card = mountCard(server);
  try {
    await vi.waitFor(() => expect(server.requests).toHaveLength(1));
    server.answer(0);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('old'));

    // Another session edits the deal.
    server.commit('elsewhere');
    const sent = lastSendOrder();
    card.tick();
    expect(lastSendOrder()).toBe(sent + 1);
    card.tick();
    expect(lastSendOrder()).toBe(sent + 1);
    await vi.waitFor(() => expect(server.requests).toHaveLength(2));
    server.answer(1);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('elsewhere'));

    let finish!: () => void;
    const saving = card.cells.save(
      key,
      'mine',
      () =>
        new ResultAsync(
          new Promise<Result<undefined, never>>((resolve) => {
            finish = () => resolve(ok(undefined));
          })
        )
    );
    card.tick();
    expect(lastSendOrder()).toBe(sent + 1);
    server.commit('mine');
    finish();
    await vi.waitFor(() => expect(lastSendOrder()).toBe(sent + 2));
    await vi.waitFor(() => expect(server.requests).toHaveLength(3));
    server.answer(2);
    await saving;
    expect(stored(card.entries)).toBe('mine');
  } finally {
    card.dispose();
  }
});

it('keeps the cards a later read fails to refresh', async () => {
  const server = heldServer();
  const card = mountCard(server);
  try {
    await vi.waitFor(() => expect(server.requests).toHaveLength(1));
    server.answer(0);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('old'));

    card.tick();
    await vi.waitFor(() => expect(server.requests).toHaveLength(2));
    server.fail(1);
    await vi.waitFor(() => expect(card.entries.fetching()).toBe(false));
    expect(stored(card.entries)).toBe('old');
    expect(card.entries.failed()).toBe(false);
  } finally {
    card.dispose();
  }
});

it('shows a saved value until a read sent after the save answers', async () => {
  const server = heldServer();
  const card = mountCard(server, { withLoadingReader: true });
  try {
    await vi.waitFor(() => expect(server.requests).toHaveLength(1));
    server.answer(0);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('old'));

    // A poll goes out and reads the value before the save commits.
    card.tick();
    await vi.waitFor(() => expect(server.requests).toHaveLength(2));
    const saving = card.cells.save(key, 'new', () => {
      server.commit('new');
      return okAsync(undefined);
    });
    await vi.waitFor(() => expect(server.requests).toHaveLength(3));

    server.answer(1);
    await vi.waitFor(() => expect(card.entries.answeredSend()).toBeDefined());
    expect(stored(card.entries)).toBe('old');
    expect(card.cells.shown(key, stored(card.entries) ?? null)).toBe('new');

    server.answer(2);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('new'));
    expect(card.cells.shown(key, 'stored')).toBe('stored');
    await saving;
  } finally {
    card.dispose();
  }
});

it('drops a value whose save fails', async () => {
  const server = heldServer();
  const card = mountCard(server);
  try {
    await vi.waitFor(() => expect(server.requests).toHaveLength(1));
    server.answer(0);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('old'));

    const saved = await card.cells.save(key, 'new', () => errAsync('refused'));
    expect(saved.isErr()).toBe(true);
    expect(card.cells.shown(key, 'old')).toBe('old');
    expect(server.requests).toHaveLength(1);
  } finally {
    card.dispose();
  }
});

it('keeps a saved value over a poll sent before the save that answers last', async () => {
  const server = heldServer();
  const card = mountCard(server, { withLoadingReader: true });
  try {
    await vi.waitFor(() => expect(server.requests).toHaveLength(1));
    server.answer(0);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('old'));

    card.tick();
    await vi.waitFor(() => expect(server.requests).toHaveLength(2));
    const saving = card.cells.save(key, 'new', () => {
      server.commit('new');
      return okAsync(undefined);
    });
    await vi.waitFor(() => expect(server.requests).toHaveLength(3));
    server.answer(2);
    await saving;
    expect(stored(card.entries)).toBe('new');

    // The poll's answer, read before the save, arrives last.
    server.answer(1);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('old'));
    expect(card.cells.shown(key, stored(card.entries) ?? null)).toBe('new');

    server.commit('elsewhere');
    card.tick();
    await vi.waitFor(() => expect(server.requests).toHaveLength(4));
    server.answer(3);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('elsewhere'));
    expect(card.cells.shown(key, stored(card.entries) ?? null)).toBe(
      'elsewhere'
    );
  } finally {
    card.dispose();
  }
});

it('shows edits made elsewhere after a save on a client without the on-device cache', async () => {
  const server = heldServer({ cached: false });
  const card = mountCard(server);
  try {
    await vi.waitFor(() => expect(server.requests).toHaveLength(1));
    server.answer(0);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('old'));

    const saving = card.cells.save(key, 'new', () => {
      server.commit('new');
      return okAsync(undefined);
    });
    await vi.waitFor(() => expect(server.requests).toHaveLength(2));
    server.answer(1);
    await saving;

    server.commit('elsewhere');
    card.tick();
    await vi.waitFor(() => expect(server.requests).toHaveLength(3));
    server.answer(2);
    await vi.waitFor(() => expect(stored(card.entries)).toBe('elsewhere'));
    expect(card.cells.shown(key, stored(card.entries) ?? null)).toBe(
      'elsewhere'
    );
  } finally {
    card.dispose();
  }
});
