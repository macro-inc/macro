import type { AppliedOps } from '@service-storage/generated/schemas/appliedOps';
import type { CardPosition } from '@service-storage/generated/schemas/cardPosition';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { QueryClient } from '@tanstack/solid-query';
import { errAsync, okAsync, ResultAsync } from 'neverthrow';
import { afterEach, expect, it, vi } from 'vitest';
import { allRecordsView, boardLayout } from '../../database/core/views';
import type { Pipeline } from '../core/pipeline';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';
import { createPipelineViews } from './pipeline-views';

const pipeline: Pipeline = {
  id: 'pipeline',
  databaseId: 'storage-only',
  tableId: 'records',
  primaryColumnId: 'company',
  name: 'Sales',
  userId: 'macro|owner@example.com',
  teamId: 'team',
  recordType: 'company',
  sharing: 'team',
  grant: 'owner',
  createdAt: '2026-10-01T00:00:00Z',
  trashedAt: null,
};
const allRecords = allRecordsView({
  id: 'records',
  database_id: 'storage-only',
});
const stored = (overrides: Partial<DatabaseView> = {}): DatabaseView => ({
  ...allRecords,
  id: 'view',
  name: 'Table view',
  position: 'a0',
  ...overrides,
});
const clients: QueryClient[] = [];
it('settles positions in the originating board cache without a stale refetch overwriting them', async () => {
  const { client, views, applyCrmPipelineOps } = setup();
  const first = {
    row: 'first',
    lane: { kind: 'none' as const },
    position: '40',
  };
  const moved = {
    row: 'second',
    lane: { kind: 'none' as const },
    position: '80',
  };
  client.setQueryData(crmKeys.pipelinePositions('pipeline', 'view').queryKey, [
    first,
  ]);
  client.setQueryData(
    crmKeys.pipelinePositions('pipeline', 'other').queryKey,
    []
  );
  const write = Promise.withResolvers<AppliedOps>();
  applyCrmPipelineOps.mockReturnValue(
    ResultAsync.fromSafePromise(write.promise)
  );
  const moving = views.moveCard(stored(), {
    row: 'second',
    lane: { kind: 'none' },
    before: 'first',
    after: null,
  });
  await vi.waitFor(() => expect(applyCrmPipelineOps).toHaveBeenCalled());
  const read = Promise.withResolvers<CardPosition[]>();
  const refetch = client
    .fetchQuery({
      queryKey: crmKeys.pipelinePositions('pipeline', 'view').queryKey,
      queryFn: () => read.promise,
    })
    .catch(() => undefined);
  write.resolve({
    results: [
      {
        kind: 'view',
        table: 'records',
        view: 'view',
        tableVersion: 2,
        change: { kind: 'card_moved', positions: [moved] },
      },
    ],
    changes: [],
  });
  await moving;
  read.resolve([first]);
  await refetch;
  expect(
    client.getQueryData(crmKeys.pipelinePositions('pipeline', 'view').queryKey)
  ).toEqual([first, moved]);
  expect(
    client.getQueryData(crmKeys.pipelinePositions('pipeline', 'other').queryKey)
  ).toEqual([]);
});

it('keeps the saved lane and order when a card move is refused', async () => {
  const { client, views, applyCrmPipelineOps } = setup();
  const key = crmKeys.pipelinePositions(pipeline.id, 'view').queryKey;
  const saved: CardPosition[] = [
    { row: 'second', lane: { kind: 'option', id: 'lead' }, position: '40' },
    { row: 'first', lane: { kind: 'option', id: 'lead' }, position: '80' },
  ];
  client.setQueryData(key, saved);
  applyCrmPipelineOps.mockImplementation(() => {
    expect(client.getQueryData(key)).toEqual(saved);
    return errAsync([
      { code: 'INVALID_OP', message: 'Required field missing', refusal: null },
    ]);
  });

  const result = await views.moveCard(stored(), {
    row: 'second',
    lane: { kind: 'option', id: 'qualified' },
    before: null,
    after: null,
  });

  expect(result.isErr()).toBe(true);
  expect(client.getQueryData(key)).toEqual(saved);
});

afterEach(() => {
  for (const client of clients.splice(0)) client.clear();
});

function setup(views: DatabaseView[] = []) {
  const client = new QueryClient();
  clients.push(client);
  client.setQueryData(crmKeys.pipelineTable(pipeline.id).queryKey, {
    views,
  } as unknown as TableDetail);
  const applyCrmPipelineOps = vi.fn();
  const deps = {
    client,
    storage: { applyCrmPipelineOps },
  } as unknown as CrmRecordDependencies;
  const cached = () =>
    client.getQueryData<TableDetail>(
      crmKeys.pipelineTable(pipeline.id).queryKey
    )?.views;
  return {
    client,
    applyCrmPipelineOps,
    cached,
    views: createPipelineViews(deps, pipeline),
  };
}

const answered = (view: DatabaseView, change: 'created' | 'updated') =>
  okAsync({
    results: [
      {
        kind: 'view',
        table: 'records',
        view: view.id,
        change: { kind: change, view },
      },
    ],
    changes: [],
  });

it('creates a view on the pipeline table through the pipeline endpoint', async () => {
  const { views, applyCrmPipelineOps, cached } = setup();
  const created = stored();
  applyCrmPipelineOps.mockReturnValue(answered(created, 'created'));
  const result = await views.create(
    allRecords,
    { name: 'Table view', layout: 'table' },
    []
  );
  expect(result.isOk()).toBe(true);
  expect(applyCrmPipelineOps).toHaveBeenCalledWith('pipeline', {
    ops: [
      {
        kind: 'view',
        table: 'records',
        view: expect.any(String),
        change: {
          kind: 'create',
          view: {
            name: 'Table view',
            query: allRecords.query,
            layout: { kind: 'table', columns: [] },
          },
        },
      },
    ],
  });
  expect(cached()).toEqual([created]);
});

it('adds a Status column and its board in one batch when nothing can group', async () => {
  const { views, applyCrmPipelineOps } = setup();
  applyCrmPipelineOps.mockReturnValue(answered(stored(), 'created'));
  await views.create(
    allRecords,
    { name: 'Board view', layout: 'board', groupBy: { kind: 'new-status' } },
    []
  );
  const [, { ops }] = applyCrmPipelineOps.mock.calls[0];
  expect(ops.map((op: { kind: string }) => op.kind)).toEqual([
    'column',
    'view',
  ]);
});

it('shows a change ahead of the answer and restores the saved view even when refetch fails', async () => {
  const saved = stored({
    query: {
      ...allRecords.query,
      sort: [{ column: 'company', direction: 'ascending' }],
    },
  });
  const { client, views, applyCrmPipelineOps, cached } = setup([saved]);
  const invalidate = vi.spyOn(client, 'invalidateQueries');
  applyCrmPipelineOps.mockImplementation(() => {
    expect(cached()?.[0]?.query.sort).toEqual([
      { column: 'revenue', direction: 'descending' },
    ]);
    return errAsync([
      { code: 'CONTENDED', message: 'Pipeline is busy', refusal: null },
    ]);
  });
  const result = await views.update(saved, {
    query: {
      ...saved.query,
      sort: [{ column: 'revenue', direction: 'descending' }],
    },
  });
  expect(result.isErr()).toBe(true);
  // Restored before the caller sees the error, even without a successful refetch.
  expect(cached()?.[0]).toEqual(saved);
  expect(invalidate).toHaveBeenCalledWith({
    queryKey: crmKeys.pipelineTable(pipeline.id).queryKey,
  });
});

it('preserves an earlier saved update when a queued follow-up update fails', async () => {
  const initial = stored({ name: 'Original' });
  const renamed = { ...initial, name: 'Renamed' };
  const { views, applyCrmPipelineOps, cached } = setup([initial]);
  const first = Promise.withResolvers<AppliedOps>();
  applyCrmPipelineOps
    .mockReturnValueOnce(ResultAsync.fromSafePromise(first.promise))
    .mockReturnValueOnce(
      errAsync([
        { code: 'CONTENDED', message: 'Pipeline is busy', refusal: null },
      ])
    );

  const firstUpdate = views.update(initial, { name: 'Renamed' });
  const secondUpdate = views.update(renamed, {
    query: {
      ...renamed.query,
      sort: [{ column: 'revenue', direction: 'descending' }],
    },
  });

  expect(cached()?.[0]?.name).toBe('Renamed');
  expect(cached()?.[0]?.query.sort).toEqual([
    { column: 'revenue', direction: 'descending' },
  ]);

  first.resolve({
    results: [
      {
        kind: 'view',
        table: 'records',
        view: initial.id,
        tableVersion: 2,
        change: { kind: 'updated', view: renamed },
      },
    ],
    changes: [],
  });

  expect((await firstUpdate).isOk()).toBe(true);
  expect((await secondUpdate).isErr()).toBe(true);
  expect(cached()?.[0]).toEqual(renamed);
});

it('restores a view in its original position when removal is refused', async () => {
  const first = stored({ id: 'first', name: 'First', position: 'a0' });
  const second = stored({ id: 'second', name: 'Second', position: 'a1' });
  const { views, applyCrmPipelineOps, cached } = setup([first, second]);
  applyCrmPipelineOps.mockImplementation(() => {
    expect(cached()).toEqual([second]);
    return errAsync([
      { code: 'CONTENDED', message: 'Pipeline is busy', refusal: null },
    ]);
  });

  const result = await views.remove(first);
  expect(result.isErr()).toBe(true);
  expect(cached()).toEqual([first, second]);
});

it('restores canonical view order when two overlapping removals are refused', async () => {
  const first = stored({ id: 'first', name: 'First', position: 'a0' });
  const second = stored({ id: 'second', name: 'Second', position: 'a1' });
  const third = stored({ id: 'third', name: 'Third', position: 'a2' });
  const { views, applyCrmPipelineOps, cached } = setup([first, second, third]);
  const removeFirst = Promise.withResolvers<void>();
  const removeSecond = Promise.withResolvers<void>();
  applyCrmPipelineOps
    .mockReturnValueOnce(
      ResultAsync.fromSafePromise(removeFirst.promise).andThen(() =>
        errAsync([
          { code: 'CONTENDED', message: 'Pipeline is busy', refusal: null },
        ])
      )
    )
    .mockReturnValueOnce(
      ResultAsync.fromSafePromise(removeSecond.promise).andThen(() =>
        errAsync([
          { code: 'CONTENDED', message: 'Pipeline is busy', refusal: null },
        ])
      )
    );

  const firstRemoval = views.remove(first);
  const secondRemoval = views.remove(second);
  expect(cached()).toEqual([third]);

  // First fails before second: both captured optimistic index 0 previously,
  // which produced [second, first, third] instead of [first, second, third].
  removeFirst.resolve();
  expect((await firstRemoval).isErr()).toBe(true);
  removeSecond.resolve();
  expect((await secondRemoval).isErr()).toBe(true);
  expect(cached()).toEqual([first, second, third]);
});

it('preserves a committed board layout when a queued rename fails afterwards', async () => {
  const tableView = stored({ name: 'Pipeline' });
  const boardView: DatabaseView = {
    ...tableView,
    layout: boardLayout('status-col', []),
  };
  const { views, applyCrmPipelineOps, cached } = setup([tableView]);
  const boardWrite = Promise.withResolvers<AppliedOps>();
  applyCrmPipelineOps
    .mockReturnValueOnce(ResultAsync.fromSafePromise(boardWrite.promise))
    .mockReturnValueOnce(
      errAsync([
        { code: 'CONTENDED', message: 'Pipeline is busy', refusal: null },
      ])
    );

  const boardChange = views.showAsBoardWithStatusColumn(tableView, []);
  const queuedRename = views.update(tableView, { name: 'Renamed' });
  expect(cached()?.[0]?.name).toBe('Renamed');

  boardWrite.resolve({
    results: [
      {
        kind: 'view',
        table: 'records',
        view: tableView.id,
        tableVersion: 2,
        change: { kind: 'updated', view: boardView },
      },
    ],
    changes: [],
  });

  expect((await boardChange).isOk()).toBe(true);
  expect((await queuedRename).isErr()).toBe(true);
  expect(cached()?.[0]).toEqual(boardView);
});

it('replaces a stale reinserted view with the confirmed view when a queued removal fails', async () => {
  const initial = stored({ name: 'Pipeline' });
  const sorted: DatabaseView = {
    ...initial,
    query: {
      ...initial.query,
      sort: [{ column: 'revenue', direction: 'descending' }],
    },
  };
  const { client, views, applyCrmPipelineOps, cached } = setup([initial]);
  const sortWrite = Promise.withResolvers<AppliedOps>();
  const deleteWrite = Promise.withResolvers<void>();
  applyCrmPipelineOps
    .mockReturnValueOnce(ResultAsync.fromSafePromise(sortWrite.promise))
    .mockReturnValueOnce(
      ResultAsync.fromSafePromise(deleteWrite.promise).andThen(() =>
        errAsync([
          { code: 'CONTENDED', message: 'Pipeline is busy', refusal: null },
        ])
      )
    );

  const sortUpdate = views.update(initial, { query: sorted.query });
  const queuedRemoval = views.remove(sorted);
  expect(cached()).toEqual([]);

  sortWrite.resolve({
    results: [
      {
        kind: 'view',
        table: 'records',
        view: initial.id,
        tableVersion: 2,
        change: { kind: 'updated', view: sorted },
      },
    ],
    changes: [],
  });
  expect((await sortUpdate).isOk()).toBe(true);

  // An overlapping table read reinserts the stale pre-sort row before removal settles.
  client.setQueryData<TableDetail>(
    crmKeys.pipelineTable(pipeline.id).queryKey,
    (detail) => detail && { ...detail, views: [initial] }
  );

  deleteWrite.resolve();
  expect((await queuedRemoval).isErr()).toBe(true);
  expect(cached()).toEqual([sorted]);
});
