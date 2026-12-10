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

// A write waits for `releaseWrites()` unless `answerWrites` is set; while
// `failWrites` is set it is refused, while `loseCreates` is set a new record's
// answer is lost, and while `failRefreshes` is set the rows can't be read
// again. `writesSent` counts the writes sent.
const held: (() => void)[] = [];
Reflect.set(window, 'releaseWrites', () => {
  for (const release of held.splice(0)) release();
});
Reflect.set(window, 'failWrites', false);
Reflect.set(window, 'answerWrites', false);
Reflect.set(window, 'writesSent', 0);
Reflect.set(window, 'loseCreates', false);
Reflect.set(window, 'failRefreshes', false);

// A read publishes what the writes stored; while `holdReads` is set it waits
// for `releaseReads()`.
let stored = rows();
let storedVersion = version();
const heldReads: (() => void)[] = [];
Reflect.set(window, 'holdReads', false);
Reflect.set(window, 'releaseReads', () => {
  for (const release of heldReads.splice(0)) release();
});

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
      : ResultAsync.fromSafePromise(
          Reflect.get(window, 'holdReads')
            ? new Promise<void>((resolve) => heldReads.push(resolve))
            : Promise.resolve()
        ).map(() => {
          setRows(stored);
          setVersion(storedVersion);
        }),
  write: (mutation) => {
    if (Reflect.get(window, 'failWrites')) return errAsync(refused);
    Reflect.set(window, 'writesSent', Reflect.get(window, 'writesSent') + 1);
    if (mutation.kind === 'create' && Reflect.get(window, 'loseCreates'))
      return errAsync({ kind: 'outcome-unknown' } as const);
    return ResultAsync.fromSafePromise(
      Reflect.get(window, 'answerWrites')
        ? Promise.resolve()
        : new Promise<void>((resolve) => held.push(resolve))
    ).map(() => {
      stored = optimisticRows(stored, [mutation]);
      storedVersion += 1;
      return { version: storedVersion, insertedRowIds: [] };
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
