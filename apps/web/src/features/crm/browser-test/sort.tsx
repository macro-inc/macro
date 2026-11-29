import '@app/index.css';
import type { ColumnDetail } from '@service-storage/generated/schemas/columnDetail';
import type { StorageRow } from '@service-storage/generated/schemas/storageRow';
import type { StorageRowsQuery } from '@service-storage/generated/schemas/storageRowsQuery';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { errAsync, okAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { DatabaseProvider } from '../../database/context/database';
import type { DatabaseViewState } from '../../database/core/view-state';
import { DatabaseRecords } from '../../database/views/database-records';
import type { Pipeline } from '../core/pipeline';
import { createPipelineApi } from '../queries/pipeline-data';

// A large synthetic pipeline whose reads take as long as a slow server's, so
// what a sort shows while its rows load is visible.
const ROWS = 1000;
const PAGE = 100;
const params = new URLSearchParams(location.search);
const delay = Number(params.get('delay') ?? 150);
const wait = () => new Promise((resolve) => setTimeout(resolve, delay));

const id = (n: number) =>
  `00000000-0000-0000-0000-${String(n).padStart(12, '0')}`;
const pipeline: Pipeline = {
  id: id(1),
  databaseId: id(2),
  tableId: id(3),
  primaryColumnId: id(4),
  teamId: id(5),
  userId: 'macro|owner@example.com',
  name: 'Renewals',
  recordType: null,
  sharing: 'private',
  grant: 'owner',
  createdAt: '2026-10-01T00:00:00Z',
  trashedAt: null,
};
function column(columnId: string, name: string, position: string) {
  return {
    sql_name: name,
    writable: true,
    shared_outside_database: false,
    column: {
      id: columnId,
      table_id: pipeline.tableId,
      property_definition_id: columnId,
      position,
      config: null,
      display_name: null,
      infer_type: false,
      nullable: true,
      protections: [],
    },
    definition: {
      definition: {
        id: columnId,
        display_name: name,
        data_type: 'STRING',
        specific_entity_type: null,
        is_multi_select: false,
        is_system: false,
        is_metadata: false,
        owner: { scope: 'database', database_id: pipeline.databaseId },
        created_at: pipeline.createdAt,
        updated_at: pipeline.createdAt,
      },
      property_options: [],
    },
  } satisfies ColumnDetail;
}
const table: TableDetail = {
  table: {
    id: pipeline.tableId,
    database_id: pipeline.databaseId,
    name: 'Records',
    position: 'a0',
    version: 1,
  },
  sql_name: 'Records',
  columns: [column(id(4), 'Name', 'a0'), column(id(6), 'Region', 'a1')],
  views: [],
};
const regions = ['North', 'East', 'South', 'West'];
// Names count down, so an ascending sort reverses the first screen.
const rows: StorageRow[] = Array.from({ length: ROWS }, (_, index) => ({
  rowId: id(1000 + index),
  cells: {
    [id(4)]: {
      type: 'String',
      value: `Account ${String(ROWS - index).padStart(4, '0')}`,
    },
    [id(6)]: { type: 'String', value: regions[index % regions.length]! },
  },
}));
const text = (row: StorageRow, column: string) => {
  const cell = row.cells[column];
  return cell?.type === 'String' ? cell.value : '';
};
function sorted(query: StorageRowsQuery['query']) {
  const key = query?.sort?.[0];
  if (!key) return rows;
  const direction = key.direction === 'ascending' ? 1 : -1;
  return [...rows].sort(
    (a, b) => direction * text(a, key.column).localeCompare(text(b, key.column))
  );
}

function Fixture() {
  const [reads, setReads] = createSignal(0);
  const [view, setView] = createSignal<DatabaseViewState>({
    query: { filter: null },
    layout: { kind: 'table', columns: [] },
  });
  const api = createPipelineApi(
    {
      getCrmPipelineTable: async () => {
        await wait();
        return okAsync(table);
      },
      queryCrmPipelineRows: async (_id, request) => {
        await wait();
        setReads((value) => value + 1);
        const all = sorted(request.query);
        const start = request.after ? Number(request.after) : 0;
        return okAsync({
          rows: all.slice(start, start + PAGE),
          version: table.table.version,
          next: start + PAGE < all.length ? String(start + PAGE) : null,
        });
      },
      applyCrmPipelineOps: () =>
        errAsync([
          {
            code: 'INVALID_OP' as const,
            message: 'Read-only fixture',
            refusal: null,
          },
        ]),
    },
    pipeline
  );
  return (
    <QueryClientProvider
      client={
        new QueryClient({ defaultOptions: { queries: { retry: false } } })
      }
    >
      <main class="flex h-screen flex-col bg-panel text-ink">
        <output aria-label="Row reads">{reads()}</output>
        {/* What the host would persist to the view. */}
        <output aria-label="View sort">
          {JSON.stringify(view().query.sort ?? [])}
        </output>
        <DatabaseProvider
          api={api}
          tableId={pipeline.tableId}
          view={view()}
          capabilities={{ editRows: true, editColumns: true }}
        >
          <DatabaseRecords
            view={view()}
            stored={false}
            onViewChange={(change) =>
              setView((current) => ({ ...current, ...change }))
            }
          />
        </DatabaseProvider>
      </main>
    </QueryClientProvider>
  );
}
render(Fixture, document.getElementById('root')!);
