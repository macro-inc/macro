import '../../../src/index.css';
import { DatabaseBoard } from '@app/features/database/components/database-board';
import { DatabaseMentionLabel } from '@app/features/database/components/database-mention-label';
import { GridCell } from '@app/features/database/components/grid-cell';
import { RowName } from '@app/features/database/components/row-name';
import { toCellTimeRange } from '@app/features/database/core/cell-date-range';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import type { GridCellEditorOptions } from '@app/features/database/core/grid-cell-editor';
import type { DatabaseRow } from '@app/features/database/core/table';
import { DatabaseTableView } from '@app/features/database/views/database-table-view';
import { DatabaseTimelineView } from '@app/features/database/views/database-timeline-view';
import { addDays, startOfDay } from 'date-fns';
import type { Accessor, JSX } from 'solid-js';
import { Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';

/** `?view=table` or `?view=timeline` shows those views of the same records; the board otherwise. */
const view = new URLSearchParams(location.search).get('view');

const owner: DatabaseViewColumn = {
  id: 'owner',
  name: 'Owner',
  dataType: 'ENTITY',
  specificEntityType: 'USER',
  isMultiSelect: false,
  options: [],
  writable: true,
  primary: true,
};

const stage: DatabaseViewColumn = {
  id: 'stage',
  name: 'Stage',
  dataType: 'SELECT_STRING',
  isMultiSelect: false,
  options: [
    { id: 'todo', label: 'To do', color: null },
    { id: 'done', label: 'Done', color: null },
  ],
  writable: true,
};

const dates: DatabaseViewColumn = {
  id: 'dates',
  name: 'Dates',
  dataType: 'DATE_RANGE',
  isMultiSelect: false,
  options: [],
  writable: true,
};

const PEOPLE: Record<string, { name: string; initials: string }> = {
  ada: { name: 'Ada Lovelace', initials: 'AL' },
  grace: { name: 'Grace Hopper', initials: 'GH' },
};

/** A person without a photo, whose avatar shows their initials. */
function Person(props: { id: string }) {
  const person = () => PEOPLE[props.id] ?? { name: props.id, initials: '?' };
  return (
    <DatabaseMentionLabel
      name={person().name}
      entityType="USER"
      icon={<span class="text-[8px]">{person().initials}</span>}
    />
  );
}

const renderMentionValue = (id: string) => <Person id={id} />;

const today = startOfDay(new Date());
const ROWS: DatabaseRow[] = [
  {
    rowId: 'ada',
    cells: {
      owner: 'ada',
      stage: 'todo',
      dates: toCellTimeRange({
        allDay: true,
        start: today,
        end: addDays(today, 3),
      }),
    },
  },
  { rowId: 'grace', cells: { owner: 'grace', stage: 'todo', dates: null } },
];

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
      renderMentionValue={renderMentionValue}
      onWrite={async () => true}
      onAddOption={async () => true}
    />
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('missing root');

render(
  () => (
    <div class="flex h-screen flex-col">
      <Switch
        fallback={
          <DatabaseBoard
            rows={ROWS.slice(0, 1)}
            columns={[owner, stage]}
            groupColumn={stage}
            board={{
              lanes: [
                {
                  key: { kind: 'option', id: 'todo' },
                  hidden: false,
                  cards: ['ada'],
                },
                {
                  key: { kind: 'option', id: 'done' },
                  hidden: false,
                  cards: [],
                },
              ],
            }}
            layout={{
              kind: 'board',
              title: 'owner',
              groupBy: 'stage',
              lanes: [],
              cardFields: [],
              hideEmptyLanes: false,
            }}
            canEdit
            rowPending={() => false}
            onOpen={() => {}}
            onMove={async () => true}
            onCreate={async () => true}
            renderMentionValue={renderMentionValue}
            renderCell={cell}
          />
        }
      >
        <Match when={view === 'table'}>
          <DatabaseTableView
            name="People"
            rows={ROWS}
            columns={[owner, stage]}
            titleColumnId="owner"
            sort={[]}
            widths={{ owner: 200, stage: 140 }}
            canEdit
            pending={false}
            renderRowName={(row) => (
              <RowName
                row={row()}
                column={owner}
                renderMentionValue={renderMentionValue}
              />
            )}
            onOpen={() => {}}
            onSort={() => {}}
            renderCell={cell}
          />
        </Match>
        <Match when={view === 'timeline'}>
          <DatabaseTimelineView
            view={{
              query: { filter: null, sort: [] },
              layout: {
                kind: 'timeline',
                range: 'dates',
                title: 'owner',
                groupBy: null,
                barFields: [],
                colorBy: null,
              },
            }}
            rows={ROWS}
            columns={[owner, stage, dates]}
            canEdit
            filtered={false}
            rowPending={() => false}
            onOpen={() => {}}
            onWrite={async () => true}
            renderMentionValue={renderMentionValue}
          />
        </Match>
      </Switch>
    </div>
  ),
  root
);
