import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import type { StorageRowsQuery } from '@service-storage/generated/schemas/storageRowsQuery';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  QueryObserver,
} from '@tanstack/solid-query';
import { errAsync, ok, okAsync, ResultAsync } from 'neverthrow';
import {
  createRenderEffect,
  createRoot,
  createSignal,
  Suspense,
} from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { DatabaseViewState } from '../../database/core/view-state';
import { createTableController } from '../../database/primitives/table-controller';
import { createDatabaseApiSource } from '../../database/queries/api-source';
import type { Pipeline } from '../core/pipeline';
import {
  createPipelinePoll,
  createPipelineWrites,
} from '../primitives/pipeline-poll';
import { crmKeys } from './keys';
import {
  createPipelineApi,
  pipelineCell,
  pipelineViewColumn,
} from './pipeline-data';

const track = vi.spyOn(analytics, 'track').mockImplementation(() => {});

const pipeline: Pipeline = {
  id: 'pipeline',
  databaseId: 'storage-only',
  tableId: 'records',
  primaryColumnId: 'company',
  name: 'Sales',
  userId: 'macro|owner@example.com',
  teamId: 'team',
  recordType: 'company',
  sharing: 'private',
  grant: 'owner',
  createdAt: '2026-10-01T00:00:00Z',
  trashedAt: null,
};
const table: TableDetail = {
  sql_name: 'Records',
  table: {
    id: 'records',
    database_id: 'storage-only',
    name: 'Records',
    position: 'a0',
    version: 1,
  },
  views: [],
  columns: [
    {
      sql_name: 'Company',
      writable: true,
      shared_outside_database: false,
      column: {
        id: 'company',
        table_id: 'records',
        property_definition_id: 'definition',
        position: 'a0',
        config: null,
        display_name: null,
        infer_type: false,
      },
      definition: {
        definition: {
          id: 'definition',
          display_name: 'Company',
          data_type: 'ENTITY',
          specific_entity_type: 'COMPANY',
          is_multi_select: false,
          is_system: false,
          is_metadata: false,
          owner: { scope: 'database', database_id: 'storage-only' },
          created_at: '2026-10-01T00:00:00Z',
          updated_at: '2026-10-01T00:00:00Z',
        },
        property_options: [],
      },
    },
  ],
};
const clients: QueryClient[] = [];

function rowsPage(ids: string[], next: string | null, version = 1) {
  return okAsync({
    rows: ids.map((id) => ({
      rowId: `row${id}`,
      cells: {
        company: {
          type: 'EntityReference' as const,
          value: [
            {
              entity_id: `company${id}`,
              entity_type: 'COMPANY' as const,
              specific_message_id: null,
            },
          ],
        },
      },
    })),
    next,
    version,
  });
}

function sortedView(direction: 'ascending' | 'descending'): DatabaseViewState {
  return {
    query: { filter: null, sort: [{ column: 'company', direction }] },
    layout: { kind: 'table', columns: [] },
  };
}

it('accepts commercial metadata with its default-empty monetary roles omitted', () => {
  const column = pipelineViewColumn(table.columns[0], {
    ...pipeline,
    commercialFields: {},
  });
  expect(column.primary).toBe(true);
  expect(column.currencyColumnId).toBeUndefined();
  expect(column.fixedOptions).toBe(false);
});

it('uses the pipeline default currency for monetary currency columns and falls back to USD', () => {
  const currencyDetail = {
    ...table.columns[0],
    column: { ...table.columns[0].column, id: 'revenue_currency' },
    definition: {
      ...table.columns[0].definition,
      definition: {
        ...table.columns[0].definition.definition,
        display_name: 'Revenue currency',
        data_type: 'SELECT_STRING' as const,
        specific_entity_type: null,
      },
    },
  };
  const commercialFields = {
    outcome: 'outcome',
    money: [{ amount: 'revenue', currency: 'revenue_currency' }],
  };

  expect(
    pipelineViewColumn(currencyDetail, {
      ...pipeline,
      commercialFields,
      defaultCurrency: 'CAD',
    }).defaultValue
  ).toBe('CAD');
  expect(
    pipelineViewColumn(currencyDetail, {
      ...pipeline,
      commercialFields,
    }).defaultValue
  ).toBe('USD');
});

afterEach(() => {
  cleanup();
  for (const client of clients.splice(0)) client.clear();
});

function setup(writable = true) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  clients.push(client);
  const storage = {
    getCrmPipelineTable: vi.fn(async () =>
      okAsync({
        ...table,
        columns: table.columns.map((column) => ({ ...column, writable })),
      })
    ),
    queryCrmPipelineRows: vi.fn(
      async (_id: string, { after }: StorageRowsQuery) =>
        after ? rowsPage(['2'], null) : rowsPage(['1'], 'row1')
    ),
    applyCrmPipelineOps: vi.fn(() =>
      okAsync({
        results: [
          {
            kind: 'rows' as const,
            table: 'records',
            tableVersion: 2,
            change: { kind: 'inserted' as const, rows: ['row3'] },
          },
        ],
        changes: [],
      })
    ),
  };
  const api = createPipelineApi({ storage, client }, pipeline);
  const [view, setView] = createSignal<DatabaseViewState>({
    query: { filter: null },
    layout: { kind: 'table', columns: [] },
  });
  const loading: boolean[] = [];
  let data!: ReturnType<typeof createDatabaseApiSource>;
  function Host() {
    data = createDatabaseApiSource({
      api,
      client,
      tableId: pipeline.tableId,
      view,
    });
    createRenderEffect(() => loading.push(data.rows.loading()));
    return <div>{data.rows.snapshot()?.rows.length ?? 'loading'}</div>;
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Suspense fallback="loading">
        <Host />
      </Suspense>
    </QueryClientProvider>
  ));
  return { storage, data: () => data, client, api, setView, loading };
}

it('reads all pages through pipeline identity and supplies primary references to the shared grid', async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  expect(host.storage.getCrmPipelineTable).toHaveBeenCalledWith('pipeline');
  expect(host.storage.queryCrmPipelineRows).toHaveBeenCalledWith('pipeline', {
    after: 'row1',
    query: { filter: null },
    rowIds: undefined,
  });
  expect(host.data().rows.columns()[0].primary).toBe(true);
  expect(host.data().rows.snapshot()?.rows[1].cells.company).toBe('company2');
});

it('keeps column identity when a background refresh returns the same schema', async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  const columns = host.data().rows.columns();
  expect((await host.data().rows.refresh('refresh')).isOk()).toBe(true);
  expect(host.data().rows.columns()).toBe(columns);
});

it('keeps the rows on screen while a new sort reads its order', async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  const settled = host.loading.length;
  let release!: () => void;
  host.storage.queryCrmPipelineRows.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        release = () => resolve(rowsPage(['2', '1'], null));
      })
  );
  host.setView(sortedView('descending'));
  await waitFor(() => expect(release).toBeDefined());
  expect(host.data().rows.refreshing()).toBe(true);
  expect(
    host
      .data()
      .rows.snapshot()
      ?.rows.map((row) => row.rowId)
  ).toEqual(['row1', 'row2']);
  release();
  await waitFor(() =>
    expect(
      host
        .data()
        .rows.snapshot()
        ?.rows.map((row) => row.rowId)
    ).toEqual(['row2', 'row1'])
  );
  expect(host.loading.slice(settled)).not.toContain(true);
});

it('sorts without reading the table again while its version holds', async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  const tableReads = host.storage.getCrmPipelineTable.mock.calls.length;
  host.storage.queryCrmPipelineRows.mockImplementationOnce(async () =>
    rowsPage(['2', '1'], null)
  );
  host.setView(sortedView('descending'));
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows[0].rowId).toBe('row2')
  );
  expect(host.storage.getCrmPipelineTable).toHaveBeenCalledTimes(tableReads);
});

it('reads the table again when a page arrives at a newer version', async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  const tableReads = host.storage.getCrmPipelineTable.mock.calls.length;
  host.storage.getCrmPipelineTable.mockImplementation(async () =>
    okAsync({ ...table, table: { ...table.table, version: 2 } })
  );
  host.storage.queryCrmPipelineRows.mockImplementationOnce(async () =>
    rowsPage(['2', '1'], null, 2)
  );
  host.setView(sortedView('descending'));
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows[0].rowId).toBe('row2')
  );
  expect(host.storage.getCrmPipelineTable).toHaveBeenCalledTimes(
    tableReads + 1
  );
  expect(host.data().rows.snapshot()?.version).toBe(2);
});

it('reads the table afresh for the editor while an older read is in flight', async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  const at = (version: number) => ({
    ...table,
    table: { ...table.table, version },
  });
  let releaseOlder!: () => void;
  host.storage.getCrmPipelineTable
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          releaseOlder = () => resolve(okAsync(at(1)));
        })
    )
    .mockImplementation(async () => okAsync(at(2)));
  host.storage.queryCrmPipelineRows.mockImplementationOnce(async () =>
    rowsPage(['1'], null, 2)
  );
  const page = host.api.readRows({
    tableId: pipeline.tableId,
    query: { filter: null },
  });
  await waitFor(() => expect(releaseOlder).toBeDefined());
  const editor = await host.api.readTable(pipeline.tableId);
  expect(editor._unsafeUnwrap().version).toBe(2);
  releaseOlder();
  expect((await page)._unsafeUnwrap().tableVersion).toBe(2);
});

it("reads a page again when a teammate's write lands between the page and its table read", async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  host.storage.getCrmPipelineTable.mockImplementation(async () =>
    okAsync({ ...table, table: { ...table.table, version: 3 } })
  );
  const pageReads = host.storage.queryCrmPipelineRows.mock.calls.length;
  host.storage.queryCrmPipelineRows
    .mockImplementationOnce(async () => rowsPage(['1'], null, 2))
    .mockImplementationOnce(async () => rowsPage(['1', '3'], null, 3));
  const page = await host.api.readRows({
    tableId: pipeline.tableId,
    query: { filter: null },
  });
  expect(page._unsafeUnwrap().tableVersion).toBe(3);
  expect(page._unsafeUnwrap().rows.map((row) => row.rowId)).toEqual([
    'row1',
    'row3',
  ]);
  expect(host.storage.queryCrmPipelineRows).toHaveBeenCalledTimes(
    pageReads + 2
  );
});

it('fails a page read after three reads behind a table that keeps moving', async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  host.storage.getCrmPipelineTable.mockImplementation(async () =>
    okAsync({ ...table, table: { ...table.table, version: 2 } })
  );
  expect((await host.api.readTable(pipeline.tableId)).isOk()).toBe(true);
  const pageReads = host.storage.queryCrmPipelineRows.mock.calls.length;
  const tableReads = host.storage.getCrmPipelineTable.mock.calls.length;
  host.storage.queryCrmPipelineRows.mockImplementation(async () =>
    rowsPage(['1'], null, 1)
  );
  const page = await host.api.readRows({
    tableId: pipeline.tableId,
    query: { filter: null },
  });
  expect(page.isErr()).toBe(true);
  expect(host.storage.queryCrmPipelineRows).toHaveBeenCalledTimes(
    pageReads + 3
  );
  expect(host.storage.getCrmPipelineTable).toHaveBeenCalledTimes(tableReads);
});

it('writes references through the pipeline operation endpoint and returns the inserted row identity', async () => {
  const host = setup();
  await waitFor(() => expect(host.data().rows.snapshot()).toBeDefined());
  const result = await host
    .data()
    .rows.write(
      { kind: 'create', values: { company: 'company3' } },
      undefined,
      false
    );
  expect(result.isOk() && result.value.insertedRowIds).toEqual(['row3']);
  expect(host.storage.applyCrmPipelineOps).toHaveBeenCalledWith('pipeline', {
    ops: [
      {
        kind: 'rows',
        table: 'records',
        change: {
          kind: 'insert',
          rows: [
            [
              {
                column: 'company',
                value: {
                  type: 'entities',
                  value: [{ entityType: 'COMPANY', entityId: 'company3' }],
                },
              },
            ],
          ],
        },
      },
    ],
  });
});

it('refuses a write to a read-only source before calling storage', async () => {
  const host = setup(false);
  await waitFor(() => expect(host.data().rows.snapshot()).toBeDefined());
  const result = await host
    .data()
    .rows.write(
      { kind: 'cell', rowId: 'row1', columnId: 'company', value: 'other' },
      undefined,
      false
    );
  expect(result.isErr() && result.error.kind).toBe('read-only-column');
  expect(host.storage.applyCrmPipelineOps).not.toHaveBeenCalled();
});

it('maps single and multiple entity values without leaking transport objects into cells', () => {
  const column = table.columns[0];
  const value = {
    type: 'EntityReference' as const,
    value: [
      {
        entity_id: 'one',
        entity_type: 'COMPANY' as const,
        specific_message_id: null,
      },
    ],
  };
  expect(pipelineCell(value, column)).toBe('one');
  expect(
    pipelineCell(value, {
      ...column,
      definition: {
        ...column.definition,
        definition: { ...column.definition.definition, is_multi_select: true },
      },
    })
  ).toBe('["one"]');
  expect(pipelineCell(undefined, column)).toBeNull();
});

it('shows a value type from a newer server as an empty cell', () => {
  const fromNewerServer = JSON.parse('{"type":"Rating","value":4}');
  expect(pipelineCell(fromNewerServer, table.columns[0])).toBeNull();
});

it('forwards the complete query and retained row request to the pipeline endpoint', async () => {
  const host = setup();
  const query = {
    filter: null,
    sort: [{ column: 'company', direction: 'descending' as const }],
  };
  await host.api.readRows({
    tableId: 'records',
    query,
    cursor: 'after',
    rowIds: ['held'],
  });
  expect(host.storage.queryCrmPipelineRows).toHaveBeenCalledWith('pipeline', {
    after: 'after',
    query,
    rowIds: ['held'],
  });
  const other = await host.api.readRows({ tableId: 'other-pipeline', query });
  expect(other.isErr()).toBe(true);
});

it('preserves unknown insert outcomes through the shared writer', async () => {
  const host = setup();
  await waitFor(() => expect(host.data().rows.snapshot()).toBeDefined());
  const apply = vi.spyOn(host.api, 'applyOps').mockReturnValueOnce(
    errAsync({
      code: 'NETWORK_ERROR',
      refusal: null,
      message: 'Connection lost',
    })
  );
  const result = await host
    .data()
    .rows.write(
      { kind: 'create', values: { company: 'company3' } },
      undefined,
      false
    );
  expect(result.isErr() && result.error.kind).toBe('outcome-unknown');
  expect(apply).toHaveBeenCalledTimes(1);
});

it('reports committed pipeline writes as entries edited, never refused ones', async () => {
  track.mockReset();
  const host = setup();
  const ops = [
    {
      kind: 'rows' as const,
      table: 'records',
      change: { kind: 'insert' as const, rows: [[]] },
    },
  ];

  await host.api.applyOps({ ops });
  const refused = createPipelineApi(
    {
      client: host.client,
      storage: {
        ...host.storage,
        applyCrmPipelineOps: () =>
          errAsync([{ code: 'CONFLICT', message: 'Changed.', refusal: null }]),
      },
    },
    pipeline
  );
  await refused.applyOps({ ops });

  expect(track).toHaveBeenCalledExactlyOnceWith('crm_pipeline_entries_edited', {
    pipelineId: 'pipeline',
    recordType: 'company',
    surface: 'pipeline',
    insertedRows: 1,
    updatedRows: 0,
    deletedRows: 0,
  });
});

it('refreshes the view settings schema after adding or deleting a column, but not after row writes', async () => {
  const host = setup();
  await waitFor(() => expect(host.data().rows.snapshot()).toBeDefined());
  const queryKey = crmKeys.pipelineTable(pipeline.id).queryKey;
  let schema = table;
  const observer = new QueryObserver(host.client, {
    queryKey,
    queryFn: async () => schema,
  });
  const unsubscribe = observer.subscribe(() => {});
  try {
    await observer.refetch();
    schema = {
      ...table,
      columns: [
        ...table.columns,
        {
          ...table.columns[0],
          column: { ...table.columns[0].column, id: 'priority' },
        },
      ],
    };
    const added = await host.api.applyOps({
      ops: [
        {
          kind: 'column',
          table: 'records',
          column: 'priority',
          change: {
            kind: 'create',
            definition: {
              source: 'new',
              name: 'Priority',
              type: { type: 'text' },
            },
          },
        },
      ],
    });
    expect(added.isOk()).toBe(true);
    expect(
      host.client
        .getQueryData<TableDetail>(queryKey)
        ?.columns.map(({ column }) => column.id)
    ).toEqual(['company', 'priority']);
    schema = table;
    await host.api.applyOps({
      ops: [
        {
          kind: 'rows',
          table: 'records',
          change: { kind: 'insert', rows: [[]] },
        },
      ],
    });
    expect(
      host.client
        .getQueryData<TableDetail>(queryKey)
        ?.columns.map(({ column }) => column.id)
    ).toEqual(['company', 'priority']);
    await host.api.applyOps({
      ops: [
        {
          kind: 'column',
          table: 'records',
          column: 'priority',
          change: { kind: 'delete' },
        },
      ],
    });
    expect(
      host.client
        .getQueryData<TableDetail>(queryKey)
        ?.columns.map(({ column }) => column.id)
    ).toEqual(['company']);
  } finally {
    unsubscribe();
  }
});

/** Holds every rows read until the test answers it. */
function holdReads(host: ReturnType<typeof setup>) {
  const held: { retained: boolean; answer: (ids: string[]) => void }[] = [];
  let started = 0;
  host.storage.queryCrmPipelineRows.mockImplementation(
    (_id: string, { rowIds }: StorageRowsQuery) =>
      new Promise((resolve) => {
        started++;
        held.push({
          retained: rowIds !== undefined,
          answer: (ids) => resolve(rowsPage(ids, null)),
        });
      })
  );
  const answer = (
    which: (read: { retained: boolean }) => boolean,
    ids = ['1', '2']
  ) => {
    for (const read of held.filter(which)) {
      held.splice(held.indexOf(read), 1);
      read.answer(ids);
    }
  };
  return {
    started: () => started,
    answerAll: () => answer(() => true),
    answerListed: (ids: string[]) => answer((read) => !read.retained, ids),
  };
}

/** Polls the host's rows on demand rather than on a timer. */
function poll(host: ReturnType<typeof setup>, writing = () => false) {
  let tick!: () => void;
  const dispose = createRoot((dispose) => {
    createPipelinePoll(host.data().rows, writing, (next) => {
      tick = next;
      return () => {};
    });
    return dispose;
  });
  return { tick: () => tick(), dispose };
}

it("starts no read while a save's own read of the rows is out", async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  const reads = holdReads(host);
  const before = host.storage.queryCrmPipelineRows.mock.calls.length;
  const polling = poll(host);
  const { controller, dispose } = createRoot((dispose) => ({
    controller: createTableController(host.data().rows),
    dispose,
  }));
  const saved = controller.save({
    kind: 'cell',
    rowId: 'row1',
    columnId: 'company',
    value: 'company9',
  });
  await waitFor(() => expect(host.data().rows.refreshing()).toBe(true));
  polling.tick();
  polling.tick();
  await waitFor(() => {
    reads.answerAll();
    expect(host.data().rows.refreshing()).toBe(false);
  });
  expect((await saved).isOk()).toBe(true);
  expect(controller.refreshWarning()).toBe(false);
  expect(host.storage.queryCrmPipelineRows).toHaveBeenCalledTimes(before + 1);
  dispose();
  polling.dispose();
});

it("polls again only once the pipeline's writes are answered", async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  const reads = holdReads(host);
  const writes = createPipelineWrites();
  const polling = poll(host, writes.writing);
  let answer!: () => void;
  const write = writes.track(
    new ResultAsync(
      new Promise<ReturnType<typeof ok<undefined>>>((resolve) => {
        answer = () => resolve(ok(undefined));
      })
    )
  );
  polling.tick();
  expect(reads.started()).toBe(0);
  answer();
  await write;
  polling.tick();
  await waitFor(() => expect(reads.started()).toBe(1));
  reads.answerAll();
  polling.dispose();
});

it('starts no read while the read of an edited row is out', async () => {
  const host = setup();
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(2)
  );
  host.data().rows.retain(() => ['row1']);
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.retained).toHaveLength(2)
  );
  const reads = holdReads(host);
  const polling = poll(host);
  fireAndForget(host.data().rows.refresh('after-write'), 'crm');
  await waitFor(() => expect(reads.started()).toBe(2));
  reads.answerListed(['1']);
  await waitFor(() =>
    expect(host.data().rows.snapshot()?.rows).toHaveLength(1)
  );
  polling.tick();
  expect(reads.started()).toBe(2);
  reads.answerAll();
  await waitFor(() => expect(host.data().rows.refreshing()).toBe(false));
  polling.tick();
  await waitFor(() => expect(reads.started()).toBeGreaterThan(2));
  reads.answerAll();
  polling.dispose();
});

it('maps hydrated entity-property columns and cells and refreshes schema on set_entity_property', async () => {
  const entityPropertyColumn: TableDetail['columns'][number] = {
    sql_name: 'Company Tier',
    writable: false,
    shared_outside_database: false,
    entity_property_status: 'available',
    entity_property_target_name: 'Tier',
    column: {
      id: 'company-tier',
      table_id: 'records',
      property_definition_id: 'tier-placeholder',
      position: 'a1',
      config: {
        kind: 'entity_property',
        source_column_id: 'company',
        target: { kind: 'property', propertyId: 'tier-def' },
      },
      display_name: 'Company Tier',
      infer_type: false,
    },
    definition: {
      definition: {
        id: 'tier-placeholder',
        display_name: 'Company Tier',
        data_type: 'SELECT_STRING',
        specific_entity_type: null,
        is_multi_select: false,
        is_system: false,
        is_metadata: false,
        owner: { scope: 'database', database_id: 'storage-only' },
        created_at: '2026-10-01T00:00:00Z',
        updated_at: '2026-10-01T00:00:00Z',
      },
      property_options: [
        {
          id: 'opt-enterprise',
          property_definition_id: 'tier-def',
          display_order: 0,
          value: { type: 'string', value: 'Enterprise' },
          color: null,
          created_at: '2026-10-01T00:00:00Z',
          updated_at: '2026-10-01T00:00:00Z',
        },
      ],
    },
  };

  const viewColumn = pipelineViewColumn(entityPropertyColumn, pipeline);
  expect(viewColumn.writable).toBe(false);
  expect(viewColumn.dataType).toBe('SELECT_STRING');
  expect(viewColumn.entityProperty).toEqual({
    sourceColumnId: 'company',
    targetPropertyId: 'tier-def',
    targetPropertyName: 'Tier',
    targetStatus: 'available',
  });
  expect(viewColumn.options).toEqual([
    { id: 'opt-enterprise', label: 'Enterprise', color: null },
  ]);
  expect(
    pipelineCell(
      { type: 'SelectOption', value: ['opt-enterprise'] },
      entityPropertyColumn
    )
  ).toBe('Enterprise');

  const host = setup();
  await waitFor(() => expect(host.data().rows.snapshot()).toBeDefined());
  const queryKey = crmKeys.pipelineTable(pipeline.id).queryKey;
  let schema: TableDetail = {
    ...table,
    columns: [...table.columns, entityPropertyColumn],
  };
  const observer = new QueryObserver(host.client, {
    queryKey,
    queryFn: async () => schema,
  });
  const unsubscribe = observer.subscribe(() => {});
  try {
    await observer.refetch();
    schema = {
      ...schema,
      columns: [
        table.columns[0],
        {
          ...entityPropertyColumn,
          column: {
            ...entityPropertyColumn.column,
            config: {
              kind: 'entity_property',
              source_column_id: 'company',
              target: { kind: 'property', propertyId: 'industry-def' },
            },
          },
        },
      ],
    };
    const updated = await host.api.applyOps({
      ops: [
        {
          kind: 'column',
          table: 'records',
          column: 'company-tier',
          change: {
            kind: 'set_entity_property',
            sourceColumn: 'company',
            target: { kind: 'property', propertyId: 'industry-def' },
          },
        },
      ],
    });
    expect(updated.isOk()).toBe(true);
    const refreshed = host.client
      .getQueryData<TableDetail>(queryKey)
      ?.columns.find(({ column }) => column.id === 'company-tier');
    expect(refreshed?.column.config).toEqual({
      kind: 'entity_property',
      source_column_id: 'company',
      target: { kind: 'property', propertyId: 'industry-def' },
    });
  } finally {
    unsubscribe();
  }
});

it('refreshes entity-property target options at an unchanged table version when schema is invalidated', async () => {
  const tierColumn = (
    options: TableDetail['columns'][number]['definition']['property_options']
  ): TableDetail['columns'][number] => ({
    sql_name: 'Company Tier',
    writable: false,
    shared_outside_database: false,
    entity_property_status: 'available',
    entity_property_target_name: 'Tier',
    column: {
      id: 'company-tier',
      table_id: 'records',
      property_definition_id: 'tier-placeholder',
      position: 'a1',
      config: {
        kind: 'entity_property',
        source_column_id: 'company',
        target: { kind: 'property', propertyId: 'tier-def' },
      },
      display_name: 'Company Tier',
      infer_type: false,
    },
    definition: {
      definition: {
        id: 'tier-placeholder',
        display_name: 'Company Tier',
        data_type: 'SELECT_STRING',
        specific_entity_type: null,
        is_multi_select: false,
        is_system: false,
        is_metadata: false,
        owner: { scope: 'database', database_id: 'storage-only' },
        created_at: '2026-10-01T00:00:00Z',
        updated_at: '2026-10-01T00:00:00Z',
      },
      property_options: options,
    },
  });

  const optA = {
    id: 'opt-a',
    property_definition_id: 'tier-def',
    display_order: 0,
    value: { type: 'string' as const, value: 'Starter' },
    color: null,
    created_at: '2026-10-01T00:00:00Z',
    updated_at: '2026-10-01T00:00:00Z',
  };
  const optB = {
    id: 'opt-b',
    property_definition_id: 'tier-def',
    display_order: 1,
    value: { type: 'string' as const, value: 'Growth' },
    color: null,
    created_at: '2026-10-01T00:00:00Z',
    updated_at: '2026-10-01T00:00:00Z',
  };

  let currentOptions = [optA];
  let currentOptionId = 'opt-a';
  const client = new QueryClient();
  clients.push(client);
  const storage = {
    getCrmPipelineTable: vi.fn(async () =>
      ok({
        ...table,
        columns: [...table.columns, tierColumn(currentOptions)],
      })
    ),
    queryCrmPipelineRows: vi.fn(async () =>
      ok({
        rows: [
          {
            rowId: 'row1',
            cells: {
              'company-tier': {
                type: 'SelectOption' as const,
                value: [currentOptionId],
              },
            },
          },
        ],
        next: null,
        version: 1,
      })
    ),
    applyCrmPipelineOps: vi.fn(),
  };

  const api = createPipelineApi({ storage, client }, pipeline);
  const first = await api.readRows({
    tableId: 'records',
    query: { filter: null },
  });
  expect(first.isOk()).toBe(true);
  if (first.isOk()) {
    expect(first.value.rows[0].cells['company-tier']).toBe('Starter');
  }

  // External option added without bumping table.version (still version 1).
  currentOptions = [optA, optB];
  currentOptionId = 'opt-b';
  await client.invalidateQueries({
    queryKey: crmKeys.pipelineSchema(pipeline.id).queryKey,
    refetchType: 'none',
  });

  const second = await api.readRows({
    tableId: 'records',
    query: { filter: null },
  });
  expect(second.isOk()).toBe(true);
  if (second.isOk()) {
    expect(second.value.rows[0].cells['company-tier']).toBe('Growth');
  }
  expect(storage.getCrmPipelineTable).toHaveBeenCalledTimes(2);
});
