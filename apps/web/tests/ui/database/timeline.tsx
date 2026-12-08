import '@fontsource-variable/inter';
import '../../../src/index.css';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { toCellTimeRange } from '../../../src/features/database/core/cell-date-range';
import type { DatabaseViewColumn } from '../../../src/features/database/core/database-view';
import type { DatabaseRow } from '../../../src/features/database/core/table';
import type { DatabaseViewState } from '../../../src/features/database/core/view-state';
import { DatabaseTimelineView } from '../../../src/features/database/views/database-timeline-view';
import { macroDarkTheme } from '../../../src/features/theme/themes/macro-dark';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

/**
 * The production timeline with the app's styles and a host that keeps its
 * records in memory. `?grouped` groups by stage, `?empty` starts without
 * records, `?fields` shows each record's notes on its bar, `?readonly` views
 * without edit rights, `?theme=dark` uses the dark theme.
 */
const params = new URLSearchParams(location.search);
const name: DatabaseViewColumn = {
  id: 'name',
  name: 'Name',
  dataType: 'STRING',
  options: [],
  isMultiSelect: false,
  writable: true,
  primary: true,
};
const COLUMNS: DatabaseViewColumn[] = [
  name,
  {
    ...name,
    primary: false,
    id: 'dates',
    name: 'Dates',
    dataType: 'DATE_RANGE',
  },
  {
    ...name,
    primary: false,
    id: 'stage',
    name: 'Stage',
    dataType: 'SELECT_STRING',
    options: [
      { id: 'plan', label: 'Plan', color: '#0091FF' },
      { id: 'build', label: 'Build', color: '#8E4EC6' },
      { id: 'ship', label: 'Ship', color: '#46A758' },
    ],
  },
  { ...name, primary: false, id: 'notes', name: 'Notes' },
];

/** Midnight `offset` days from today, local time. */
function day(offset: number) {
  const date = new Date();
  date.setHours(0, 0, 0, 0);
  date.setDate(date.getDate() + offset);
  return date;
}

function allDay(start: number, end: number) {
  return toCellTimeRange({ allDay: true, start: day(start), end: day(end) });
}

function timed(offset: number, startHour: number, endHour: number) {
  const start = day(offset);
  start.setHours(startHour);
  const end = day(offset);
  end.setHours(endHour);
  return toCellTimeRange({ allDay: false, start, end });
}

const RECORDS: DatabaseRow[] = [
  ['Research interviews', allDay(-9, -3), 'Plan'],
  ['Write the brief', allDay(-4, 1), 'Plan'],
  ['Kickoff meeting', timed(0, 10, 11), 'Plan'],
  ['Design review', allDay(2, 6), 'Build'],
  [
    'Build the prototype',
    allDay(-2, 24),
    'Build',
    'Covers the editor, the sync layer and the first round of fixes',
  ],
  ['Usability test', allDay(8, 10), 'Build'],
  ['Launch', allDay(14, 14), 'Ship'],
  ['Write the announcement', allDay(11, 15), 'Ship'],
  ['Unscheduled follow-up', null, 'Ship'],
].map(([title, dates, stage, notes = null], index) => ({
  rowId: `row-${index}`,
  cells: { name: title, dates, stage, notes },
}));

function Fixture() {
  const [rows, setRows] = createSignal(params.has('empty') ? [] : RECORDS);
  const [view, setView] = createSignal<DatabaseViewState>({
    query: { filter: null, sort: [] },
    layout: {
      kind: 'timeline',
      range: 'dates',
      title: 'name',
      groupBy: params.has('grouped') ? 'stage' : null,
      barFields: params.has('fields') ? ['notes'] : [],
      colorBy: params.has('grouped') ? 'stage' : null,
    },
  });
  return (
    <div class="flex h-dvh flex-col bg-panel text-ink">
      <DatabaseTimelineView
        view={view()}
        rows={rows()}
        columns={COLUMNS}
        canEdit={!params.has('readonly')}
        filtered={false}
        rowPending={() => false}
        onViewChange={(change) =>
          setView((current) => ({ ...current, ...change }))
        }
        onOpen={() => {}}
        onCreate={async ({ values }) => {
          setRows((current) => [
            ...current,
            { rowId: `row-${current.length}`, cells: { name: '', ...values } },
          ]);
          return true;
        }}
        onWrite={async (rowId, columnId, value) => {
          setRows((current) =>
            current.map((row) =>
              row.rowId === rowId
                ? { ...row, cells: { ...row.cells, [columnId]: value } }
                : row
            )
          );
          return true;
        }}
      />
    </div>
  );
}

const dark = params.get('theme') === 'dark';
document.documentElement.dataset.themeLight = String(!dark);
for (const [key, token] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(key, token);
const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
