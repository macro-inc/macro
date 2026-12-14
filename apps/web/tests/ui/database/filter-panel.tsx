import '@fontsource-variable/inter';
import '../../../src/index.css';
import type { FilterGroup } from '@core/database-sql/generated/types';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import type { DatabaseViewColumn } from '../../../src/features/database/core/database-view';
import { FilterPanel } from '../../../src/features/database-shared/database-view-filters';
import { macroDarkTheme } from '../../../src/features/theme/themes/macro-dark';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

/**
 * A view's Filter panel over fixture columns, saving into the "Saved filter"
 * output. `?filter=group` starts with a condition and an "any of" group,
 * `&stages=all` picks every stage in that condition, `?theme=dark` draws the
 * dark theme.
 */
const params = new URLSearchParams(location.search);
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const COLUMNS: DatabaseViewColumn[] = [
  {
    id: 'stage',
    name: 'Stage',
    dataType: 'SELECT_STRING',
    options: [
      { id: 'lead', label: 'Lead', color: '#0091FF' },
      { id: 'demo', label: 'Demo', color: '#46A758' },
      { id: 'customer', label: 'Customer', color: '#8E4EC6' },
      { id: 'churned', label: 'Churned', color: '#F76B15' },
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
    id: 'value',
    name: 'Deal value',
    dataType: 'NUMBER',
    options: [],
    isMultiSelect: false,
    writable: true,
  },
];

const GROUPED: FilterGroup = {
  conjunction: 'and',
  conditions: [
    {
      kind: 'condition',
      column: 'stage',
      test: { kind: 'options', operator: 'isAnyOf', options: ['demo'] },
    },
    {
      kind: 'group',
      conjunction: 'or',
      conditions: [
        {
          kind: 'condition',
          column: 'owner',
          test: { kind: 'text', operator: 'contains', value: 'Sam' },
        },
        {
          kind: 'condition',
          column: 'value',
          test: { kind: 'number', operator: 'greaterThan', value: 10000 },
        },
      ],
    },
  ],
};

const ALL_STAGES: FilterGroup = {
  ...GROUPED,
  conditions: [
    {
      kind: 'condition',
      column: 'stage',
      test: {
        kind: 'options',
        operator: 'isAnyOf',
        options: ['lead', 'demo', 'customer', 'churned'],
      },
    },
    ...GROUPED.conditions.slice(1),
  ],
};

function FilterPanelFixture() {
  const grouped = params.get('stages') === 'all' ? ALL_STAGES : GROUPED;
  const [filter, setFilter] = createSignal<FilterGroup | null>(
    params.get('filter') === 'group' ? grouped : null
  );
  // The app derives columns from the saved view, so every save brings new ones.
  const [columns, setColumns] = createSignal(COLUMNS);
  const save = (next: FilterGroup | null) => {
    setFilter(next);
    setColumns(structuredClone(COLUMNS));
  };
  return (
    <main class="min-h-screen bg-canvas-base p-6 text-ink">
      <section
        aria-label="Filter"
        class="menu-surface inline-block max-w-full p-3"
      >
        <FilterPanel columns={columns()} filter={filter()} onChange={save} />
      </section>
      <output aria-label="Saved filter" class="hidden">
        {JSON.stringify(filter())}
      </output>
    </main>
  );
}

const dark = params.get('theme') === 'dark';
if (!dark) document.documentElement.dataset.themeLight = 'true';
for (const [name, value] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(name, value);
const root = document.getElementById('root');
if (root) render(() => <FilterPanelFixture />, root);
