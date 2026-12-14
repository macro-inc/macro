import '@fontsource-variable/inter';
import '../../../src/index.css';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { GridCell } from '../../../src/features/database/components/grid-cell';
import { ColumnFilterContext } from '../../../src/features/database/context/column-filter';
import type { DatabaseViewColumn } from '../../../src/features/database/core/database-view';
import type { DatabaseRow } from '../../../src/features/database/core/table';
import { DatabaseTableView } from '../../../src/features/database/views/database-table-view';
import { macroDarkTheme } from '../../../src/features/theme/themes/macro-dark';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';
import type { FilterGroup } from '../../../src/lib/core/database-sql/generated/types';

/**
 * The production grid where the host offers filtering from column headers, as
 * the CRM does. `?filter=or` starts from an Or filter of two conditions,
 * `?filter=or-stage` from an Or filter that tests Stage; `?off=1` leaves
 * column filtering out, as other databases do.
 */
const params = new URLSearchParams(location.search);

const COLUMNS: DatabaseViewColumn[] = [
  {
    id: 'title',
    name: 'Deal',
    dataType: 'STRING',
    options: [],
    isMultiSelect: false,
    writable: true,
  },
  {
    id: 'stage',
    name: 'Stage',
    dataType: 'SELECT_STRING',
    options: [
      { id: 'lead', label: 'Lead', color: '#0090FF' },
      { id: 'demo', label: 'Demo', color: '#46A758' },
      { id: 'customer', label: 'Customer', color: '#8E4EC6' },
    ],
    isMultiSelect: false,
    writable: true,
  },
  {
    id: 'owner',
    name: 'Owner',
    dataType: 'STRING',
    options: [],
    isMultiSelect: false,
    writable: true,
  },
  {
    id: 'won',
    name: 'Won',
    dataType: 'BOOLEAN',
    options: [],
    isMultiSelect: false,
    writable: true,
  },
];

const ROWS: DatabaseRow[] = Array.from({ length: 6 }, (_, index) => ({
  rowId: `row-${index}`,
  cells: {
    title: `Deal ${index + 1}`,
    stage: ['lead', 'demo', 'customer'][index % 3],
    owner: index % 2 ? 'Sam' : 'Alex',
    won: index % 3 === 2 ? 1 : 0,
  },
}));

const OR_FILTER: FilterGroup = {
  conjunction: 'or',
  conditions: [
    {
      kind: 'condition',
      column: 'owner',
      test: { kind: 'text', operator: 'contains', value: 'Sam' },
    },
    {
      kind: 'condition',
      column: 'title',
      test: { kind: 'text', operator: 'contains', value: 'Deal 1' },
    },
  ],
};

const OR_STAGE_FILTER: FilterGroup = {
  conjunction: 'or',
  conditions: [
    {
      kind: 'condition',
      column: 'stage',
      test: { kind: 'options', operator: 'isAnyOf', options: ['lead'] },
    },
    OR_FILTER.conditions[0],
  ],
};

const STARTS: Record<string, FilterGroup> = {
  or: OR_FILTER,
  'or-stage': OR_STAGE_FILTER,
};

const [filter, setFilter] = createSignal<FilterGroup | null>(
  STARTS[params.get('filter') ?? ''] ?? null
);

function Fixture() {
  return (
    <ColumnFilterContext.Provider
      value={
        params.has('off')
          ? undefined
          : {
              enabled: () => true,
              columns: () => COLUMNS,
              filter,
              change: setFilter,
            }
      }
    >
      <div class="flex h-dvh flex-col bg-panel text-ink">
        <DatabaseTableView
          name="Deals"
          rows={ROWS}
          columns={COLUMNS}
          titleColumnId="title"
          sort={[]}
          widths={{ title: 180, stage: 160, owner: 140, won: 120 }}
          canEdit
          pending={false}
          renderRowName={(row) => String(row().cells.title)}
          onOpen={() => {}}
          onSort={() => {}}
          renderCell={(row, column, options) => (
            <GridCell
              column={column()}
              value={row().cells[column().id] ?? null}
              canEdit
              onWrite={async () => true}
              onAddOption={async () => true}
              {...options}
            />
          )}
        />
        <output aria-label="Saved filter" class="hidden">
          {JSON.stringify(filter())}
        </output>
      </div>
    </ColumnFilterContext.Provider>
  );
}

const dark = params.get('theme') === 'dark';
for (const [key, token] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(key, token);
const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
