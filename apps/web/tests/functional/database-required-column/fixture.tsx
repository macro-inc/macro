import '../../../src/index.css';
import type { DatabaseRowsSource } from '@app/features/database/context/table-source';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import {
  type DatabaseRow,
  type DatabaseRowMutation,
  optimisticRows,
} from '@app/features/database/core/table';
import { allRecordsView } from '@app/features/database/core/views';
import type { BoardPositions } from '@app/features/database/views/database-board-view';
import { DatabaseRecordsView } from '@app/features/database/views/database-records-view';
import { okAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

const columns: DatabaseViewColumn[] = [
  {
    id: 'company',
    name: 'Company',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
    primary: true,
    nullable: false,
  },
  {
    id: 'notes',
    name: 'Notes',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'stage',
    name: 'Stage',
    dataType: 'SELECT_STRING',
    isMultiSelect: false,
    options: [
      { id: 'lead', label: 'Lead', color: null },
      { id: 'won', label: 'Won', color: null },
    ],
    writable: true,
  },
];

const [rows, setRows] = createSignal<DatabaseRow[]>([
  { rowId: 'acme', cells: { company: 'Acme', notes: 'Renewal' } },
]);
const [version, setVersion] = createSignal(1);
const writes: DatabaseRowMutation[] = [];
// The specs read every write the table sent.
Reflect.set(window, 'writes', writes);

const source: DatabaseRowsSource = {
  columns: () => columns,
  snapshot: () => ({ rows: rows(), retained: [], version: version() }),
  loading: () => false,
  refreshing: () => false,
  error: () => undefined,
  retain: () => {},
  refresh: () => okAsync(undefined),
  write: (mutation) => {
    writes.push(mutation);
    const insertedRowIds =
      mutation.kind === 'create' ? [`row-${writes.length}`] : [];
    setRows((current) =>
      mutation.kind === 'create'
        ? [...current, { rowId: insertedRowIds[0], cells: mutation.values }]
        : optimisticRows(current, [mutation])
    );
    setVersion((current) => current + 1);
    return okAsync({ version: version(), insertedRowIds });
  },
  addOption: () => okAsync(undefined),
};

const unplacedCards: BoardPositions = {
  state: () => ({ kind: 'ready', positions: [] }),
  setPositions: () => {},
  move: () => okAsync({ positions: [], tableVersion: 1 }),
};

const root = document.getElementById('root');
if (!root) throw new Error('missing root');

render(
  () => (
    <div class="flex h-screen flex-col">
      <DatabaseRecordsView
        name="Pipeline"
        source={source}
        canEdit
        view={allRecordsView({ id: 'deals', database_id: 'pipeline' })}
        stored={false}
        addColumn={() => null}
        boardPositions={unplacedCards}
      />
    </div>
  ),
  root
);
