import '../../../src/index.css';
import { DatabaseBoard } from '@app/features/database/components/database-board';
import { GridCell } from '@app/features/database/components/grid-cell';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import type { GridCellEditorOptions } from '@app/features/database/core/grid-cell-editor';
import type { DatabaseRow } from '@app/features/database/core/table';
import type {
  Board,
  LaneKey,
} from '@app/lib/core/database-sql/generated/types';
import type { Accessor, JSX } from 'solid-js';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

declare global {
  interface Window {
    /** The fields a test wrote, in order. */
    writes: string[];
    /** Clicks the page received, counted by the test. */
    clicks: number;
  }
}

window.writes = [];

const columns: DatabaseViewColumn[] = [
  {
    id: 'name',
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
  {
    id: 'notes',
    name: 'Notes',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
];

const rows: DatabaseRow[] = ['Acme', 'Globex', 'Initech'].map((name) => ({
  rowId: name.toLowerCase(),
  cells: {
    name,
    stage: 'lead',
    notes: `${name} wants a pilot for three teams before the renewal in March, then a rollout to the rest of the company.`,
  },
}));

const laneId = (lane: LaneKey) => (lane.kind === 'option' ? lane.id : '');

/** Moves show at once, as the board view's do while they save. */
const [board, setBoard] = createSignal<Board>({
  lanes: [
    {
      key: { kind: 'option', id: 'lead' },
      hidden: false,
      cards: rows.map((row) => row.rowId),
    },
    { key: { kind: 'option', id: 'won' }, hidden: false, cards: [] },
  ],
});

function move(rowId: string, lane: LaneKey) {
  setBoard((current) => ({
    lanes: current.lanes.map((each) => {
      const cards = each.cards.filter((card) => card !== rowId);
      return laneId(each.key) === laneId(lane)
        ? { ...each, cards: [...cards, rowId] }
        : { ...each, cards };
    }),
  }));
  return Promise.resolve(true);
}

function cell(
  row: Accessor<DatabaseRow>,
  column: Accessor<DatabaseViewColumn>,
  options?: GridCellEditorOptions
): JSX.Element {
  return (
    <GridCell
      {...options}
      column={column()}
      value={row().cells[column().id] ?? null}
      canEdit
      onWrite={async () => {
        window.writes.push(`${row().rowId}.${column().id}`);
        return true;
      }}
      onAddOption={async () => true}
    />
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('missing root');

render(
  () => (
    <div class="flex h-screen flex-col">
      <DatabaseBoard
        rows={rows}
        columns={columns}
        groupColumn={columns[1]}
        board={board()}
        layout={{
          kind: 'board',
          title: 'name',
          groupBy: 'stage',
          lanes: [],
          cardFields: ['notes'],
          hideEmptyLanes: false,
        }}
        canEdit
        rowPending={() => false}
        onOpen={() => {}}
        onMove={move}
        renderCell={cell}
      />
    </div>
  ),
  root
);
