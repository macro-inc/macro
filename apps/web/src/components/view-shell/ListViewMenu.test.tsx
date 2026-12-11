import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ListControlOption } from './ListDropdowns';
import type { ListViewColumnItem } from './ListViewMenu';

let coarsePointer = false;
Object.defineProperty(window, 'matchMedia', {
  writable: true,
  configurable: true,
  value: (query: string): MediaQueryList => ({
    get matches() {
      return query === '(pointer: coarse)' && coarsePointer;
    },
    media: query,
    onchange: null,
    addListener: () => {},
    removeListener: () => {},
    addEventListener: () => {},
    removeEventListener: () => {},
    dispatchEvent: () => false,
  }),
});

// Imported after matchMedia is installed: isTouchDevice reads it at load.
const { ButtonGroup } = await import('../ui/components/ButtonGroup');
const { ListViewMenu } = await import('./ListViewMenu');

/** isTouchDevice reads the pointer again on a resize. */
function setTouchDevice(touch: boolean) {
  coarsePointer = touch;
  window.dispatchEvent(new Event('resize'));
}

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
  // jsdom has none of these. Kobalte's listbox scrolls its focused option
  // into view, and the touch sheet measures itself.
  vi.stubGlobal('scrollTo', vi.fn());
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(() => {
  cleanup();
  setTouchDevice(false);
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

/**
 * The menu over one switch, a sort and columns. The switches array is rebuilt
 * on every toggle, as a list view builds it from its state. `open` false
 * mounts the menu closed and presses its button.
 */
function setupSwitch(options: { open: boolean }) {
  const [subtasks, setSubtasks] = createSignal(false);
  render(() => (
    <ListViewMenu
      open={options.open || undefined}
      sort={{ value: 'updated', options: SORTS, onChange: () => {} }}
      switches={[
        {
          id: 'subtasks',
          label: 'Show subtasks',
          checked: subtasks(),
          onChange: setSubtasks,
        },
      ]}
      columns={{
        items: COLUMNS,
        modified: false,
        onToggle: () => {},
        onReset: () => {},
      }}
    />
  ));
  if (!options.open) {
    fireEvent.click(screen.getByRole('button', { name: 'Display' }));
  }
  const panel = within(screen.getByRole('dialog'));
  /** The name of each switch of the panel, top to bottom. */
  const switches = () =>
    panel
      .getAllByRole<HTMLInputElement>('switch')
      .map((input) => input.parentElement?.textContent);
  return { subtasks, panel, switches };
}

/** Whether `later` comes after `earlier` in reading order. */
const follows = (later: Element, earlier: Element) =>
  Boolean(
    earlier.compareDocumentPosition(later) & Node.DOCUMENT_POSITION_FOLLOWING
  );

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

// A view swaps its grouping options with its layout. The select then holds a
// new option object for the same choice, which is not a change by the person.
it('reports no change when its options are replaced and the chosen one stays', () => {
  const [options, setOptions] = createSignal(GROUPS);
  const changes: Group[] = [];
  render(() => (
    <ListViewMenu
      open
      group={{
        value: 'status',
        options: options(),
        onChange: (group: Group) => changes.push(group),
      }}
    />
  ));

  setOptions(
    GROUPS.filter((option) => option.id !== 'none').map((option) => ({
      ...option,
    }))
  );

  expect(changes).toEqual([]);
  expect(
    screen.getByRole('button', { name: /Group by/ }).textContent
  ).toContain('Status');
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

it('draws a switch below the sort, above the columns', () => {
  const { panel, switches } = setupSwitch({ open: true });

  expect(switches()[0]).toBe('Show subtasks');
  expect(
    follows(
      panel.getByRole('switch', { name: 'Show subtasks' }),
      panel.getByRole('button', { name: /Sort/ })
    )
  ).toBe(true);
});

it('reports a press on a switch and keeps focus on it', () => {
  const { subtasks, panel } = setupSwitch({ open: true });
  const toggle = panel.getByRole<HTMLInputElement>('switch', {
    name: 'Show subtasks',
  });
  toggle.focus();

  fireEvent.click(toggle);

  expect(subtasks()).toBe(true);
  // The caller rebuilt its switches; the pressed one is still the same element.
  expect(toggle.isConnected).toBe(true);
  expect(toggle.checked).toBe(true);
  expect(document.activeElement).toBe(toggle);

  fireEvent.click(toggle);

  expect(subtasks()).toBe(false);
  expect(toggle.checked).toBe(false);
});

it('has no switch outside the columns unless the caller passes one', () => {
  const { columns } = setupColumns();

  expect(columns().map(([label]) => label)).not.toContain('Show subtasks');
  expect(columns()).toHaveLength(COLUMNS.length);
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

describe('on a touch device', () => {
  beforeEach(() => setTouchDevice(true));

  /** Mounts the closed menu over real signals and presses its button. */
  function openSheet(options: { sortDisabledReason?: string } = {}) {
    const [layout, setLayout] = createSignal<Layout>('list');
    const [group, setGroup] = createSignal<Group>('none');
    const [sort, setSort] = createSignal<Sort>('updated');
    render(() => (
      <ListViewMenu
        layout={{ value: layout(), options: LAYOUTS, onChange: setLayout }}
        group={{
          value: group(),
          // Rebuilt on every change, as a list view's options often are.
          options: GROUPS.map((option) => ({ ...option })),
          onChange: setGroup,
        }}
        sort={{
          value: sort(),
          options: SORTS,
          onChange: setSort,
          disabledReason: options.sortDisabledReason,
        }}
      />
    ));
    expect(screen.queryByRole('dialog')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Display' }));
    return { group, sort, sheet: within(screen.getByRole('dialog')) };
  }

  it('reports a press on the chosen sort apart from a change', () => {
    const picks: string[] = [];
    render(() => (
      <ListViewMenu
        open
        sort={{
          value: 'updated',
          options: SORTS,
          onChange: (sort: Sort) => picks.push(`change ${sort}`),
          onPickAgain: (sort: Sort) => picks.push(`again ${sort}`),
        }}
      />
    ));
    const sheet = within(screen.getByRole('dialog'));

    fireEvent.click(sheet.getByRole('radio', { name: 'Updated' }));
    fireEvent.click(sheet.getByRole('radio', { name: 'Created' }));

    expect(picks).toEqual(['again updated', 'change created']);
  });

  it('opens a sheet with the grouping and the sort, and no layout', () => {
    const { sheet } = openSheet();

    expect(sheet.getByRole('radiogroup', { name: 'Group by' })).toBeTruthy();
    expect(sheet.getByRole('radiogroup', { name: 'Sort' })).toBeTruthy();
    expect(sheet.queryByRole('radio', { name: 'Board' })).toBeNull();
  });

  it('changes the grouping and the sort from their rows', () => {
    const { group, sort, sheet } = openSheet();
    const status = sheet.getByRole('radio', { name: 'Status' });

    fireEvent.click(status);
    fireEvent.click(sheet.getByRole('radio', { name: 'Created' }));

    expect(group()).toBe('status');
    expect(sort()).toBe('created');
    // The caller rebuilt its options; the pressed row is still the same one.
    expect(status.isConnected).toBe(true);
    expect(status.getAttribute('aria-checked')).toBe('true');
    expect(
      sheet.getByRole('radio', { name: 'None' }).getAttribute('aria-checked')
    ).toBe('false');
  });

  it('shows why sorting is off in place of the sort rows', () => {
    const { sheet } = openSheet({ sortDisabledReason: 'Search order' });

    expect(sheet.getByText('Search order')).toBeTruthy();
    expect(sheet.queryByRole('radiogroup', { name: 'Sort' })).toBeNull();
    expect(sheet.queryByRole('radio', { name: 'Updated' })).toBeNull();
  });

  it('draws a switch below the sort rows, above the columns, and reports a press', () => {
    const { subtasks, panel, switches } = setupSwitch({ open: false });
    const toggle = panel.getByRole<HTMLInputElement>('switch', {
      name: 'Show subtasks',
    });

    expect(switches()[0]).toBe('Show subtasks');
    expect(follows(toggle, panel.getByRole('radio', { name: 'Created' }))).toBe(
      true
    );

    fireEvent.click(toggle);

    expect(subtasks()).toBe(true);
    expect(toggle.checked).toBe(true);
  });

  /** Mounts the closed menu over a real column list and presses its button. */
  function openColumnsSheet(
    initial: ListViewColumnItem<string>[] = COLUMNS,
    grouped = false
  ) {
    const [items, setItems] = createSignal(initial);
    const menu = () => (
      <ListViewMenu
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
    fireEvent.click(screen.getByRole('button', { name: 'Display' }));
    const sheet = within(screen.getByRole('dialog'));
    /** Each row top to bottom: its label and whether its switch is on. */
    const columns = () =>
      sheet
        .getAllByRole<HTMLInputElement>('switch')
        .map((input) => [input.parentElement?.textContent, input.checked]);
    return { sheet, columns };
  }

  it('has no Columns section unless the caller passes columns', () => {
    const { sheet } = openSheet();

    expect(sheet.queryByRole('group', { name: 'Columns' })).toBeNull();
    expect(sheet.queryByRole('switch')).toBeNull();
  });

  it('toggles the column whose switch is pressed, and Reset undoes it', () => {
    const { sheet, columns } = openColumnsSheet();
    const reset = sheet.getByRole('button', { name: 'Reset to default' });
    expect(reset).toHaveProperty('disabled', true);

    fireEvent.click(sheet.getByRole('switch', { name: 'Priority' }));

    expect(columns()).toEqual([
      ['Status', true],
      ['Assignee', true],
      ['Priority', true],
      ['Due date', false],
    ]);

    fireEvent.click(reset);

    expect(columns()).toEqual([
      ['Status', true],
      ['Assignee', true],
      ['Due date', false],
      ['Priority', false],
    ]);
  });

  it('narrows the columns from the search field', () => {
    const { sheet, columns } = openColumnsSheet(MANY_COLUMNS);

    fireEvent.input(sheet.getByRole('textbox', { name: 'Search columns' }), {
      target: { value: 'st' },
    });

    expect(columns()).toEqual([
      ['Status', true],
      ['Customer', false],
      ['Estimate', false],
    ]);
  });

  // The sheet is opened to press rows. A focused field raises the keyboard.
  it('opens with focus on the sheet when the search field is its first control', async () => {
    const { sheet } = openColumnsSheet(MANY_COLUMNS);
    expect(sheet.getByRole('textbox', { name: 'Search columns' })).toBeTruthy();

    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole('dialog'))
    );
  });

  it('keeps the search field out of the button group that holds the trigger', () => {
    const { sheet } = openColumnsSheet(MANY_COLUMNS, true);

    expect(
      sheet
        .getByRole('textbox', { name: 'Search columns' })
        .closest('[data-grouped]')
    ).toBeNull();
  });
});
