import '../../../src/index.css';
import { usePipelineViewState } from '@app/features/crm/pipeline-view-state';
import { DatabaseColumnHeader } from '@app/features/database/components/database-column-header';
import { SortPanel } from '@app/features/database/components/sort-panel';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import { withSort } from '@app/features/database/core/view-query';
import { Button } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { match } from 'ts-pattern';

const pipelineColumns: DatabaseViewColumn[] = [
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

function ViewSettingsEditor(props: { id: string }) {
  const [columnsReady, setColumnsReady] = createSignal(
    !new URLSearchParams(location.search).has('columns-pending')
  );
  const columns = pipelineColumns.filter(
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
if (!root) throw new Error('Missing fixture root');
render(() => <ViewSettingsFixture />, root);
