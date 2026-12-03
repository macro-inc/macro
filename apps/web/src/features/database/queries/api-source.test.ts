import { setupQueryPersistence } from '@queries/persistence';
import { hashKey, QueryClient } from '@tanstack/solid-query';
import { errAsync, okAsync, ResultAsync } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  DatabaseApi,
  DatabaseRowPage,
  DatabaseRowRequest,
} from '../core/api';
import type { DatabaseViewState } from '../core/view-state';
import type { DatabaseReadFailure } from '../core/write-failure';
import {
  createDatabaseApiSource,
  readDatabasePages,
  rowsScope,
  tableRowsQueryOptions,
} from './api-source';

const request = { tableId: 'table', query: { filter: null } };
function api(readRows: DatabaseApi['readRows']): DatabaseApi {
  return {
    key: ['test'],
    readRows,
    readTable: () => errAsync({ kind: 'table-unavailable' }),
    applyOps: () => okAsync({ results: [] }),
  };
}

describe('API row pagination', () => {
  it('restarts the complete read when versions differ, preserving the query', async () => {
    const read = vi
      .fn<DatabaseApi['readRows']>()
      .mockReturnValueOnce(
        okAsync({
          rows: [{ rowId: 'old', cells: {} }],
          tableVersion: 1,
          nextCursor: 'next',
        })
      )
      .mockReturnValueOnce(okAsync({ rows: [], tableVersion: 2 }))
      .mockReturnValueOnce(
        okAsync({
          rows: [{ rowId: 'new', cells: {} }],
          tableVersion: 2,
          nextCursor: 'next',
        })
      )
      .mockReturnValueOnce(
        okAsync({ rows: [{ rowId: 'last', cells: {} }], tableVersion: 2 })
      );
    const result = await readDatabasePages(api(read), request);
    expect(result._unsafeUnwrap()).toEqual({
      rows: [
        { rowId: 'new', cells: {} },
        { rowId: 'last', cells: {} },
      ],
      version: 2,
    });
    expect(read.mock.calls.map(([args]) => args.cursor)).toEqual([
      undefined,
      'next',
      undefined,
      'next',
    ]);
    expect(
      read.mock.calls.every(([args]) => args.query === request.query)
    ).toBe(true);
  });
  it('refuses a repeated cursor instead of looping forever', async () => {
    const read = vi.fn<DatabaseApi['readRows']>(() =>
      okAsync({ rows: [], tableVersion: 1, nextCursor: 'same' })
    );
    expect((await readDatabasePages(api(read), request)).isErr()).toBe(true);
    expect(read).toHaveBeenCalledTimes(2);
  });
  it('preserves retained-row requests across pages and returns read failures', async () => {
    const read = vi.fn<DatabaseApi['readRows']>(() =>
      errAsync({ kind: 'fetch', message: 'offline' })
    );
    expect(
      (
        await readDatabasePages(api(read), { ...request, rowIds: ['held'] })
      ).isErr()
    ).toBe(true);
    expect(read).toHaveBeenCalledWith({
      ...request,
      rowIds: ['held'],
      cursor: undefined,
    });
  });
});

const ascending: DatabaseViewState['query'] = {
  filter: null,
  sort: [{ column: 'name', direction: 'ascending' }],
};
const descending: DatabaseViewState['query'] = {
  filter: null,
  sort: [{ column: 'name', direction: 'descending' }],
};
const filtered: DatabaseViewState['query'] = {
  filter: {
    conjunction: 'and',
    conditions: [
      {
        kind: 'condition',
        column: 'name',
        test: { kind: 'presence', operator: 'isEmpty' },
      },
    ],
  },
};

describe('rows scope', () => {
  const key = (
    host: string,
    table: string,
    query: DatabaseViewState['query']
  ) =>
    tableRowsQueryOptions(api(vi.fn()), [host, 'database-editor', table], {
      tableId: table,
      query,
    }).queryKey;
  it('ignores only the sort', () => {
    const unsorted = rowsScope(key('crm', 'table', { filter: null }));
    expect(rowsScope(key('crm', 'table', ascending))).toBe(unsorted);
    expect(rowsScope(key('crm', 'table', descending))).toBe(unsorted);
    expect(rowsScope(key('crm', 'table', filtered))).not.toBe(unsorted);
    expect(rowsScope(key('crm', 'other', { filter: null }))).not.toBe(unsorted);
    expect(rowsScope(key('team-b', 'table', { filter: null }))).not.toBe(
      unsorted
    );
  });
});

/** A read the test answers by hand, in any order. */
type Pending = {
  query: DatabaseRowRequest['query'];
  answer(result: DatabaseRowPage | DatabaseReadFailure): void;
};

describe('API rows across view changes', () => {
  const clients: QueryClient[] = [];
  const disposers: (() => void)[] = [];
  afterEach(() => {
    for (const dispose of disposers.splice(0)) dispose();
    for (const client of clients.splice(0)) client.clear();
  });

  function mount(query: DatabaseViewState['query']) {
    const pending: Pending[] = [];
    const readRows = vi.fn<DatabaseApi['readRows']>(
      (request) =>
        new ResultAsync(
          new Promise((resolve) =>
            pending.push({
              query: request.query,
              answer: (result) =>
                resolve(
                  'rows' in result
                    ? okAsync<DatabaseRowPage, DatabaseReadFailure>(result)
                    : errAsync<DatabaseRowPage, DatabaseReadFailure>(result)
                ),
            })
          )
        )
    );
    const host: DatabaseApi = {
      key: ['test'],
      readRows,
      readTable: () =>
        okAsync({
          id: 'table',
          databaseId: 'database',
          name: 'Table',
          version: 1,
          columns: [],
        }),
      applyOps: () => okAsync({ results: [] }),
    };
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    clients.push(client);
    const [view, setView] = createSignal<DatabaseViewState>({
      query,
      layout: { kind: 'table', columns: [] },
    });
    const source = createRoot((dispose) => {
      disposers.push(dispose);
      return createDatabaseApiSource({
        api: host,
        tableId: 'table',
        view,
        client,
      }).rows;
    });
    const latest = async () => {
      await vi.waitFor(() => expect(pending.length).toBeGreaterThan(0));
      return pending.at(-1)!;
    };
    const ids = () => source.snapshot()?.rows.map((row) => row.rowId);
    return {
      source,
      client,
      pending,
      latest,
      ids,
      query: (query: DatabaseViewState['query']) =>
        setView((current) => ({ ...current, query })),
    };
  }
  const page = (...ids: string[]): DatabaseRowPage => ({
    rows: ids.map((rowId) => ({ rowId, cells: {} })),
    tableVersion: 1,
  });

  it('shows a skeleton on first load, with no rows to keep', async () => {
    const table = mount({ filter: null });
    await table.latest();
    expect(table.source.loading()).toBe(true);
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
  });

  it('keeps the current rows while a new sort loads, then shows its order', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    expect(table.source.loading()).toBe(false);
    expect(table.source.settling?.()).toBe(true);
    expect(table.ids()).toEqual(['b', 'a']);
    table.pending[1]!.answer(page('a', 'b'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['a', 'b']));
    expect(table.source.settling?.()).toBe(false);
  });

  it('never carries rows across a filter change', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(filtered);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    expect(table.source.loading()).toBe(true);
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
  });

  it('drops the kept rows and reports the failure when the sorted read fails', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    table.pending[1]!.answer({ kind: 'fetch', message: 'Forbidden' });
    await vi.waitFor(() => expect(table.source.error()).toBeDefined());
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
  });

  it('keeps no rows for the next sort after a sorted read fails', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    table.pending[1]!.answer({ kind: 'fetch', message: 'Forbidden' });
    await vi.waitFor(() => expect(table.source.error()).toBeDefined());
    table.query(descending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(3));
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
  });

  it('keeps no rows for a sort chosen as soon as the previous read fails', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    table.pending[1]!.answer({ kind: 'fetch', message: 'Forbidden' });
    // The cache has the failure; the view has not drawn it yet (that waits
    // for a timer), so check between microtasks.
    const failed = () =>
      table.client
        .getQueryCache()
        .findAll()
        .some((query) => query.state.status === 'error');
    for (let tick = 0; tick < 1000 && !failed(); tick++)
      await new Promise<void>((resolve) => queueMicrotask(resolve));
    expect(failed()).toBe(true);
    expect(table.source.error()).toBeUndefined();
    table.query(descending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(3));
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
  });

  it('keeps no rows until a read succeeds, even through cached rows', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    table.pending[1]!.answer({ kind: 'fetch', message: 'Forbidden' });
    await vi.waitFor(() => expect(table.source.error()).toBeDefined());
    // Back to the unsorted rows, cached, while they read again.
    table.query({ filter: null });
    await vi.waitFor(() => expect(table.pending).toHaveLength(3));
    table.query(descending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(4));
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
  });

  it('keeps no rows after a failure, even when an older sort answers late', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    table.query(descending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(3));
    table.pending[2]!.answer({ kind: 'fetch', message: 'Forbidden' });
    await vi.waitFor(() => expect(table.source.error()).toBeDefined());
    // The ascending read, sent before the refusal, succeeds afterwards.
    table.pending[1]!.answer(page('a', 'b'));
    await vi.waitFor(() =>
      expect(
        table.client
          .getQueryCache()
          .findAll()
          .filter((query) => query.state.status === 'success')
      ).toHaveLength(3)
    );
    table.query({
      filter: null,
      sort: [{ column: 'region', direction: 'ascending' }],
    });
    await vi.waitFor(() => expect(table.pending).toHaveLength(4));
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
  });

  // Sign-out (`clearLocalAuthSession` → `queryPersistence.clear`) and an
  // account or CRM team change (`retireVisibleSnapshots` →
  // `queryPersistence.retire`) both empty the query memory this source reads.
  it.each([
    [
      'sign-out',
      (persistence: ReturnType<typeof setupQueryPersistence>) =>
        persistence.clear(),
    ],
    [
      'account or team change',
      (persistence: ReturnType<typeof setupQueryPersistence>) =>
        persistence.retire(() => true),
    ],
  ])(
    'keeps no rows from before a %s for the next sort',
    async (_name, wipe) => {
      const table = mount({ filter: null });
      const persistence = setupQueryPersistence({
        queryClient: table.client,
        scopes: [],
      });
      (await table.latest()).answer(page('b', 'a'));
      await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
      await wipe(persistence);
      expect(table.ids()).toBeUndefined();
      table.query(ascending);
      await vi.waitFor(() => expect(table.pending.length).toBeGreaterThan(1));
      expect(table.source.settling?.()).toBe(false);
      expect(table.source.loading()).toBe(true);
      expect(table.source.snapshot()).toBeUndefined();
      persistence.dispose();
    }
  );

  it('keeps no rows when an account or team change lands while a sort loads', async () => {
    const table = mount({ filter: null });
    const persistence = setupQueryPersistence({
      queryClient: table.client,
      scopes: [],
    });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    expect(table.source.settling?.()).toBe(true);
    await persistence.retire(() => true);
    expect(table.ids()).toBeUndefined();
    table.query(descending);
    await vi.waitFor(() => expect(table.pending.length).toBeGreaterThan(2));
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
    persistence.dispose();
  });

  it('keeps no rows the cache has already collected, even after a wipe', async () => {
    const table = mount({ filter: null });
    const persistence = setupQueryPersistence({
      queryClient: table.client,
      scopes: [],
    });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    // The unsorted entry is collected while the sort waits, e.g. offline.
    const unsorted = table.client
      .getQueryCache()
      .findAll()
      .find((query) =>
        hashKey(query.queryKey).includes('"rows",{"filter":null}]')
      );
    table.client.getQueryCache().remove(unsorted!);
    await persistence.retire(() => true);
    table.query(descending);
    await vi.waitFor(() => expect(table.pending.length).toBeGreaterThan(2));
    expect(table.source.settling?.()).toBe(false);
    expect(table.source.snapshot()).toBeUndefined();
    persistence.dispose();
  });

  it('is settling, not refreshing, while a new sort loads', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['b', 'a']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    expect(table.source.settling?.()).toBe(true);
    expect(table.source.refreshing()).toBe(false);
  });

  it('shows only the latest sort when an earlier one answers last', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('c', 'a', 'b'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['c', 'a', 'b']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    table.query(descending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(3));
    expect(table.pending[1]!.query).toEqual(ascending);
    expect(table.pending[2]!.query).toEqual(descending);
    table.pending[2]!.answer(page('c', 'b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['c', 'b', 'a']));
    expect(table.source.settling?.()).toBe(false);
    table.pending[1]!.answer(page('a', 'b', 'c'));
    // Let the stale answer settle into its own cache entry.
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(table.ids()).toEqual(['c', 'b', 'a']);
    expect(table.source.settling?.()).toBe(false);
  });

  it('keeps settling until the latest sort answers, whatever answers first', async () => {
    const table = mount({ filter: null });
    (await table.latest()).answer(page('c', 'a', 'b'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['c', 'a', 'b']));
    table.query(ascending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(2));
    table.query(descending);
    await vi.waitFor(() => expect(table.pending).toHaveLength(3));
    table.pending[1]!.answer(page('a', 'b', 'c'));
    await new Promise((resolve) => setTimeout(resolve, 50));
    // The ascending answer is not the descending view's result.
    expect(table.source.settling?.()).toBe(true);
    expect(table.ids()).not.toEqual(['a', 'b', 'c']);
    table.pending[2]!.answer(page('c', 'b', 'a'));
    await vi.waitFor(() => expect(table.ids()).toEqual(['c', 'b', 'a']));
    expect(table.source.settling?.()).toBe(false);
  });
});
