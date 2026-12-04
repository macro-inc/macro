import '@app/index.css';
import { Button } from '@ui';
import { okAsync } from 'neverthrow';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { match } from 'ts-pattern';
import { DatabaseColumnHeader } from '../../database/components/database-column-header';
import { SortPanel } from '../../database/components/sort-panel';
import type { DatabaseViewColumn } from '../../database/core/database-view';
import { withSort } from '../../database/core/view-query';
import { PipelineDialog } from '../components/pipeline-dialog';
import { PipelineSidebar } from '../components/pipeline-sidebar';
import type { PipelinesSource, PipelineTransfer } from '../context/pipelines';
import type { Pipeline } from '../core/pipeline';
import type { PipelineCsvRow } from '../core/pipeline-csv';
import { usePipelineViewState } from '../pipeline-view-state';
import { PipelineView } from '../views/pipeline';

// Real creation, navigation and column-header controls. Persistence is
// local; the Rust integration suite exercises the same contract against Postgres.
function Editor(props: { pipeline: Pipeline }) {
  const generic: DatabaseViewColumn = {
    id: 'primary',
    name: 'Name',
    dataType: 'STRING',
    primary: true,
    protections: ['delete', 'change_type'],
    writable: true,
    isMultiSelect: false,
    options: [],
  };
  const [columns, setColumns] = createSignal<DatabaseViewColumn[]>(
    props.pipeline.recordType === null
      ? [generic]
      : [
          {
            id: 'primary',
            name:
              props.pipeline.recordType === 'company' ? 'Company' : 'Contact',
            dataType: 'ENTITY',
            specificEntityType:
              props.pipeline.recordType === 'company' ? 'COMPANY' : 'CONTACT',
            primary: true,
            protections: ['delete', 'change_type'],
            nullable: false,
            writable: true,
            isMultiSelect: false,
            options: [],
          },
          {
            id: 'stage',
            name: 'Stage',
            dataType: 'STRING',
            writable: true,
            isMultiSelect: false,
            options: [],
          },
        ]
  );
  return (
    <div class="flex border-b border-edge-muted" role="row">
      <For each={columns()}>
        {(column) => (
          <div class="w-64">
            <DatabaseColumnHeader
              column={column}
              canRename
              onSort={() => {}}
              onChangeType={() => okAsync(undefined)}
              onDelete={(id) => {
                setColumns((before) =>
                  before.filter((column) => column.id !== id)
                );
                return okAsync(undefined);
              }}
              onRename={(id, name) => {
                setColumns((before) =>
                  before.map((column) =>
                    column.id === id ? { ...column, name } : column
                  )
                );
                return okAsync(undefined);
              }}
            />
          </div>
        )}
      </For>
    </div>
  );
}
const transferColumns: DatabaseViewColumn[] = [
  {
    id: 'primary',
    name: 'Company',
    dataType: 'ENTITY',
    specificEntityType: 'COMPANY',
    writable: true,
    isMultiSelect: false,
    options: [],
  },
  {
    id: 'stage',
    name: 'Stage',
    dataType: 'SELECT_STRING',
    writable: true,
    isMultiSelect: false,
    options: [{ id: 'lead', label: 'Lead', color: null }],
  },
];

/** In-memory entries: each pipeline starts with Acme, and records are named by domain. */
function createTransfer(onInserted: (count: number) => void): PipelineTransfer {
  const rows: PipelineCsvRow[] = [
    { cells: { primary: 'acme.com-id', stage: 'Lead' } },
  ];
  return {
    readTable: async () => ({ columns: transferColumns, rows: [...rows] }),
    describeRecords: async (ids) =>
      new Map(
        ids.map((id) => [
          id,
          { name: id.replace(/-id$/, ''), key: id.replace(/-id$/, '') },
        ])
      ),
    resolveRecords: async (records) =>
      new Map(records.map((record) => [record.key, `${record.key}-id`])),
    insertRows: async (added) => {
      for (const cells of added) {
        const [record] = cells;
        if (record?.value.type === 'entities')
          rows.push({ cells: { primary: record.value.value[0].entityId } });
      }
      onInserted(rows.length);
    },
    refresh: async () => {},
  };
}

async function downloadCsv(content: string, filename: string) {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([content], { type: 'text/csv' }));
  link.download = filename;
  link.click();
  return { saved: true };
}

function Fixture() {
  const [pipelines, setPipelines] = createSignal<Pipeline[]>([]);
  const [selected, setSelected] = createSignal<string>();
  const [creating, setCreating] = createSignal(false);
  const [failNext, setFailNext] = createSignal(false);
  const [calls, setCalls] = createSignal(0);
  const [entries, setEntries] = createSignal(1);
  const active = () =>
    pipelines().find((pipeline) => pipeline.id === selected());
  const source: PipelinesSource = {
    pipelines,
    loading: () => false,
    error: () => false,
    readAt: () => 1,
    refresh: async () => {},
    create: async (input) => {
      setCalls((count) => count + 1);
      await new Promise((resolve) => setTimeout(resolve, 100));
      if (failNext()) {
        setFailNext(false);
        throw new Error('Test request failed');
      }
      const pipeline: Pipeline = {
        ...input,
        id: crypto.randomUUID(),
        databaseId: crypto.randomUUID(),
        tableId: crypto.randomUUID(),
        primaryColumnId: 'primary',
        teamId: 'team',
        userId: 'macro|owner@example.com',
        grant: 'owner',
        createdAt: new Date().toISOString(),
        trashedAt: null,
      };
      setPipelines((before) => [...before, pipeline]);
      return pipeline;
    },
    rename: async (id, name) => {
      setPipelines((before) =>
        before.map((p) => (p.id === id ? { ...p, name } : p))
      );
    },
    trash: async (id) => {
      setPipelines((before) => before.filter((p) => p.id !== id));
    },
  };
  return (
    <main class="flex h-screen flex-col bg-panel text-ink">
      <div class="flex gap-3 p-2">
        <Button onClick={() => setFailNext(true)}>Fail next create</Button>
        <output aria-label="Create requests">{calls()}</output>
        <output aria-label="Pipeline entries">{entries()}</output>
      </div>
      <div class="flex min-h-0 flex-1">
        <aside class="w-60 shrink-0 border-r border-edge-muted">
          <PipelineSidebar
            pipelines={pipelines()}
            activeId={selected()}
            loading={false}
            error={false}
            canCreate
            onCreate={() => setCreating(true)}
            onSelect={setSelected}
            onRetry={() => {}}
          />
        </aside>
        <div class="min-w-0 flex-1">
          <Show when={selected()} keyed>
            {(_id) => (
              <Show when={active()}>
                {(pipeline) => (
                  <PipelineView
                    pipeline={pipeline()}
                    source={source}
                    Editor={Editor}
                    Sharing={() => null}
                    onCopyLink={async () => true}
                    onTrashed={() => setSelected(undefined)}
                    transfer={{
                      source: createTransfer(setEntries),
                      downloadCsv,
                    }}
                  />
                )}
              </Show>
            )}
          </Show>
        </div>
      </div>
      <Show when={creating()}>
        <PipelineDialog
          onClose={() => setCreating(false)}
          onCreate={async (input) => {
            const pipeline = await source.create(input);
            setSelected(pipeline.id);
          }}
        />
      </Show>
    </main>
  );
}
function ViewSettingsEditor(props: { id: string }) {
  const [columnsReady, setColumnsReady] = createSignal(
    !new URLSearchParams(location.search).has('columns-pending')
  );
  const columns = transferColumns.filter(
    (column) =>
      column.id !== new URLSearchParams(location.search).get('deleted-column')
  );
  const { view, changeView } = usePipelineViewState(
    {
      id: props.id,
      tableId: `${props.id}-table`,
      databaseId: `${props.id}-db`,
    },
    () => [],
    () => (columnsReady() ? columns.map((column) => column.id) : undefined),
    () => {
      throw new Error('All records must not update a shared view');
    }
  );
  return (
    <div>
      <Show when={!columnsReady()}>
        <Button
          onClick={() =>
            changeView({
              layout: {
                kind: 'table',
                columns: [{ column: 'primary', width: 220 }],
              },
            })
          }
        >
          Resize Company column
        </Button>
        <Button onClick={() => setColumnsReady(true)}>Load columns</Button>
      </Show>
      <SortPanel columns={columns} view={view()} onChange={changeView} />
      <div class="mt-8 flex" role="row">
        <For each={columns}>
          {(column) => (
            <div class="w-64">
              <DatabaseColumnHeader
                column={column}
                onSort={(columnId, direction) =>
                  changeView({
                    query: {
                      ...view().query,
                      sort: withSort(
                        view().query.sort ?? [],
                        columnId,
                        match(direction)
                          .with('asc', () => 'ascending' as const)
                          .with('desc', () => 'descending' as const)
                          .with(null, () => null)
                          .exhaustive()
                      ),
                    },
                  })
                }
              />
            </div>
          )}
        </For>
      </div>
    </div>
  );
}

function ViewSettingsFixture() {
  const [selected, setSelected] = createSignal<string | undefined>('sales');
  return (
    <main class="h-screen bg-panel p-4 text-ink">
      <nav class="mb-4 flex gap-4">
        <Button onClick={() => setSelected(undefined)}>Leave pipeline</Button>
        <Button onClick={() => setSelected('sales')}>
          Open sales pipeline
        </Button>
        <Button onClick={() => setSelected('recruiting')}>
          Open recruiting pipeline
        </Button>
      </nav>
      <Show when={selected()} keyed>
        {(id) => <ViewSettingsEditor id={id} />}
      </Show>
    </main>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () =>
      new URLSearchParams(location.search).has('view-settings') ? (
        <ViewSettingsFixture />
      ) : (
        <Fixture />
      ),
    root
  );
