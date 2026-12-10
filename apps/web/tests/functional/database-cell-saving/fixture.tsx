import '../../../src/index.css';
import type { DatabaseRowsSource } from '@app/features/database/context/table-source';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import {
  type DatabaseRow,
  optimisticRows,
} from '@app/features/database/core/table';
import { allRecordsView } from '@app/features/database/core/views';
import type { DatabaseWriteFailure } from '@app/features/database/core/write-failure';
import type { BoardPositions } from '@app/features/database/views/database-board-view';
import { DatabaseRecordsView } from '@app/features/database/views/database-records-view';
import { errAsync, okAsync, ResultAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

const columns: DatabaseViewColumn[] = [
  {
    id: 'title',
    name: 'Name',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
    primary: true,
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
  { rowId: 'acme', cells: { title: 'Acme renewal', stage: 'Lead' } },
  { rowId: 'globex', cells: { title: 'Globex pilot', stage: 'Lead' } },
]);
const [version, setVersion] = createSignal(1);

const refused: DatabaseWriteFailure = {
  kind: 'ops',
  error: { code: 'NETWORK_ERROR', message: 'Connection lost', refusal: null },
};

// A write waits for `releaseWrites()`; while `failWrites` is set it is refused,
// while `loseCreates` is set a new record's answer is lost, and while
// `failRefreshes` is set the rows can't be read again.
const held: (() => void)[] = [];
Reflect.set(window, 'releaseWrites', () => {
  for (const release of held.splice(0)) release();
});
Reflect.set(window, 'failWrites', false);
Reflect.set(window, 'loseCreates', false);
Reflect.set(window, 'failRefreshes', false);

const source: DatabaseRowsSource = {
  columns: () => columns,
  snapshot: () => ({ rows: rows(), retained: [], version: version() }),
  loading: () => false,
  refreshing: () => false,
  error: () => undefined,
  retain: () => {},
  refresh: () =>
    Reflect.get(window, 'failRefreshes')
      ? errAsync({ kind: 'fetch', message: 'Connection lost' } as const)
      : okAsync(undefined),
  write: (mutation) => {
    if (Reflect.get(window, 'failWrites')) return errAsync(refused);
    if (mutation.kind === 'create' && Reflect.get(window, 'loseCreates'))
      return errAsync({ kind: 'outcome-unknown' } as const);
    return ResultAsync.fromSafePromise(
      new Promise<void>((resolve) => held.push(resolve))
    ).map(() => {
      setRows((current) => optimisticRows(current, [mutation]));
      setVersion((current) => current + 1);
      return { version: version(), insertedRowIds: [] };
    });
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
