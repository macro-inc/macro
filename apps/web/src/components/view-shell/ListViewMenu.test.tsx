import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ButtonGroup } from '../ui/components/ButtonGroup';
import type { ListControlOption } from './ListDropdowns';
import { type ListViewColumnItem, ListViewMenu } from './ListViewMenu';

type Layout = 'list' | 'board';
type Group = 'none' | 'status';
type Sort = 'updated' | 'created' | 'relevance';

const LAYOUTS: ListControlOption<Layout>[] = [
  { id: 'list', label: 'List' },
  { id: 'board', label: 'Board' },
];
const GROUPS: ListControlOption<Group>[] = [
  { id: 'none', label: 'None' },
  { id: 'status', label: 'Status' },
];
const SORTS: ListControlOption<Sort>[] = [
  { id: 'updated', label: 'Updated' },
  { id: 'created', label: 'Created' },
];

// Shown: Status then Assignee, in that order. Hidden: the rest.
const COLUMNS: ListViewColumnItem<string>[] = [
  { id: 'status', label: 'Status', shown: true },
  { id: 'assignee', label: 'Assignee', shown: true },
  { id: 'priority', label: 'Priority', shown: false },
  { id: 'due', label: 'Due date', shown: false },
];
const MANY_COLUMNS: ListViewColumnItem<string>[] = [
  ...COLUMNS,
  ...['Budget', 'Customer', 'Estimate', 'Region', 'Sprint'].map((label) => ({
    id: label.toLowerCase(),
    label,
    shown: false,
  })),
];

beforeEach(() => {
  // jsdom has neither; Kobalte's listbox scrolls its focused option into view.
  vi.stubGlobal('scrollTo', vi.fn());
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

/** Mounts the open menu over real signals, as a list view would. */
function setup(options: { sort?: Sort; sortDisabledReason?: string } = {}) {
  const [layout, setLayout] = createSignal<Layout>('list');
  const [group, setGroup] = createSignal<Group>('none');
  const [sort, setSort] = createSignal<Sort>(options.sort ?? 'updated');
  render(() => (
    <ListViewMenu
      open
      layout={{ value: layout(), options: LAYOUTS, onChange: setLayout }}
      group={{ value: group(), options: GROUPS, onChange: setGroup }}
      sort={{
        value: sort(),
        options: SORTS,
        onChange: setSort,
        disabledReason: options.sortDisabledReason,
      }}
    />
  ));
  return { layout, group, sort, panel: within(screen.getByRole('dialog')) };
}

/** Opens the select named `name` from the keyboard and picks `option`. */
async function choose(name: string, option: string) {
  const trigger = screen.getByRole('button', { name: new RegExp(name) });
  fireEvent.keyDown(trigger, { key: 'ArrowDown' });
  const item = await screen.findByRole('option', { name: option });
  fireEvent.pointerDown(item, { pointerType: 'mouse' });
  fireEvent.pointerUp(item, { pointerType: 'mouse' });
  fireEvent.click(item);
}

/** Mounts the open menu with a Columns section over a real column list. */
function setupColumns(
  initial: ListViewColumnItem<string>[] = COLUMNS,
  grouped = false
) {
  const [items, setItems] = createSignal(initial);
  const menu = () => (
    <ListViewMenu
      open
      grouped={grouped}
      columns={{
        items: items(),
        modified: items() !== initial,
        onToggle: (id) =>
          setItems((current) =>
            current.map((item) =>
              item.id === id ? { ...item, shown: !item.shown } : item
            )
          ),
        onReset: () => setItems(initial),
      }}
    />
  );
  render(() => (grouped ? <ButtonGroup>{menu()}</ButtonGroup> : menu()));
  const panel = within(screen.getByRole('dialog'));
  /** Each row top to bottom: its label and whether its switch is on. */
  const columns = () =>
    panel
      .getAllByRole<HTMLInputElement>('switch')
      .map((input) => [input.parentElement?.textContent, input.checked]);
  return { panel, columns };
}

it('changes the layout from its tabs', () => {
  const { layout, panel } = setup();

  fireEvent.click(panel.getByRole('radio', { name: 'Board' }));

  expect(layout()).toBe('board');
  expect(panel.getByRole('radio', { name: 'Board' })).toHaveProperty(
    'checked',
    true
  );
});

it('changes the grouping and the sort from their selects', async () => {
  const { group, sort, panel } = setup();

  await choose('Group by', 'Status');
  await choose('Sort', 'Created');

  expect(group()).toBe('status');
  expect(sort()).toBe('created');
  expect(panel.getByRole('button', { name: /Group by/ }).textContent).toContain(
    'Status'
  );
});

it('shows why sorting is off in place of the sort and disables it', () => {
  const { panel } = setup({ sortDisabledReason: 'Search order' });

  const sort = panel.getByRole('button', { name: /Sort/ });

  expect(sort.textContent).toContain('Search order');
  expect(sort.textContent).not.toContain('Updated');
  expect(sort).toHaveProperty('disabled', true);
});

// A search can order by something the sort options don't list.
it('shows why sorting is off when the sort is none of the options', () => {
  const { panel } = setup({
    sort: 'relevance',
    sortDisabledReason: 'Search order',
  });

  expect(panel.getByRole('button', { name: /Sort/ }).textContent).toContain(
    'Search order'
  );
});

it('lists the shown columns in their order, then the hidden ones by label', () => {
  const { columns } = setupColumns();

  expect(columns()).toEqual([
    ['Status', true],
    ['Assignee', true],
    ['Due date', false],
    ['Priority', false],
  ]);
});

it('toggles the column whose switch is pressed and keeps focus on it', () => {
  const { panel, columns } = setupColumns();
  const assignee = panel.getByRole('switch', { name: 'Assignee' });
  assignee.focus();

  fireEvent.click(assignee);

  expect(columns()).toEqual([
    ['Status', true],
    ['Assignee', false],
    ['Due date', false],
    ['Priority', false],
  ]);
  // The row moved to the hidden columns, and a moved element loses focus.
  expect(document.activeElement).toBe(assignee);
});

it('enables Reset only while the columns are modified', () => {
  const { panel, columns } = setupColumns();
  const reset = panel.getByRole('button', { name: 'Reset to default' });
  expect(reset).toHaveProperty('disabled', true);

  fireEvent.click(panel.getByRole('switch', { name: 'Priority' }));
  expect(reset).toHaveProperty('disabled', false);
  fireEvent.click(reset);

  expect(columns()).toEqual([
    ['Status', true],
    ['Assignee', true],
    ['Due date', false],
    ['Priority', false],
  ]);
  expect(reset).toHaveProperty('disabled', true);
});

it('offers search only past 8 columns, and search narrows the rows', () => {
  const eight = setupColumns(MANY_COLUMNS.slice(0, 8));
  expect(eight.panel.queryByRole('searchbox')).toBeNull();
  cleanup();

  const { panel, columns } = setupColumns(MANY_COLUMNS);
  expect(columns()).toHaveLength(9);

  fireEvent.input(panel.getByRole('searchbox'), { target: { value: ' ST ' } });

  expect(columns()).toEqual([
    ['Status', true],
    ['Customer', false],
    ['Estimate', false],
  ]);
});

// The header mounts the menu as a segment of a button group. The panel is
// portaled out of that group, so its search field keeps its own frame.
it('keeps the search field out of the button group that holds the trigger', () => {
  const { panel } = setupColumns(MANY_COLUMNS, true);

  expect(panel.getByRole('searchbox').closest('[data-grouped]')).toBeNull();
});
