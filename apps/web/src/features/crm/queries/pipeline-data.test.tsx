import { analytics } from '@app/lib/analytics';
import type { StorageRowsQuery } from '@service-storage/generated/schemas/storageRowsQuery';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  QueryObserver,
} from '@tanstack/solid-query';
import { errAsync, okAsync } from 'neverthrow';
import { Suspense } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { createDatabaseApiSource } from '../../database/queries/api-source';
import type { Pipeline } from '../core/pipeline';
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

it('accepts commercial metadata with its default-empty monetary roles omitted', () => {
  const column = pipelineViewColumn(table.columns[0], {
    ...pipeline,
    commercialFields: {},
  });
  expect(column.primary).toBe(true);
  expect(column.currencyColumnId).toBeUndefined();
  expect(column.fixedOptions).toBe(false);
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
        okAsync({
          rows: [
            {
              rowId: after ? 'row2' : 'row1',
              cells: {
                company: {
                  type: 'EntityReference' as const,
                  value: [
                    {
                      entity_id: after ? 'company2' : 'company1',
                      entity_type: 'COMPANY' as const,
                      specific_message_id: null,
                    },
                  ],
                },
              },
            },
          ],
          next: after ? null : 'row1',
          version: 1,
        })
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
  let data!: ReturnType<typeof createDatabaseApiSource>;
  function Host() {
    data = createDatabaseApiSource({
      api,
      client,
      tableId: pipeline.tableId,
      view: () => ({
        query: { filter: null },
        layout: { kind: 'table', columns: [] },
      }),
    });
    return <div>{data.rows.snapshot()?.rows.length ?? 'loading'}</div>;
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Suspense fallback="loading">
        <Host />
      </Suspense>
    </QueryClientProvider>
  ));
  return { storage, data: () => data, client, api };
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
